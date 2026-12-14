//! MCP requests: live sessions with list and call, and one-shot calls (CLI).

mod process;

use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use sendrook_http::HttpError;
use sendrook_mcp::client::{Client, ClientInfo, LogLine};
use sendrook_mcp::error::McpError;
use sendrook_mcp::http::HttpTransport;
use sendrook_mcp::stdio::{StdioTransport, split_command};
use sendrook_model::{
    CloseBy, Diagnostic, ErrorInfo, HeaderOrigin, HttpVersion, Id, McpCall, McpCallKind,
    McpCallResult, McpEntry, McpServerInfo, McpSpec, McpTransport, MessageDir, Request,
    RequestKind, Response, ResponseBody, SendContext, SentHeader, SentRequest, SessionCmd,
    SessionEvent, SessionMessage, Size, Timing,
};
use serde_json::Value;
use tokio::process::Child;
use tokio::sync::mpsc;
use tokio_util::bytes::Bytes;
use tokio_util::sync::CancellationToken;

use crate::chain::{self, Parsed};
use crate::console::{Finish, Recording};
use crate::drafts::current;
use crate::history::{Seen, Sending};
use crate::send::{Prepare, Prepared, ScopeScripts, SendScope, canonical_root, checked};
use crate::session::history::{Entry, Head};
use crate::session::{Cmd, Live, PREVIEW_BYTES};
use crate::trust::ScriptGate;
use crate::vars::{Working, interpolate};
use crate::{Engine, EngineError, SessionHandle};

/// Log lines the client may queue before it waits for the driver.
const LOG_LINES: usize = 256;
/// Bound of every request when the request sets no timeout.
const NO_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);
/// Longest wait for an HTTP server to take the end of its session.
const HTTP_CLOSE: Duration = Duration::from_secs(1);

/// The outcome of a one-shot call ([`Engine::mcp_once`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpOnce {
    pub server: McpServerInfo,
    pub call: McpCall,
    pub result: McpCallResult,
}

fn info(e: &EngineError) -> ErrorInfo {
    ErrorInfo {
        code: e.code().into(),
        message: e.to_string(),
        detail: e.args(),
    }
}

/// `text` cut to at most `max` bytes on a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The arguments of a call, parsed after interpolation: blank = none.
fn arguments(text: &str) -> Result<Option<Value>, McpError> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(text)
        .map(Some)
        .map_err(|e| McpError::ArgumentsInvalid {
            line: u32::try_from(e.line()).unwrap_or(u32::MAX),
            column: u32::try_from(e.column()).unwrap_or(u32::MAX),
        })
}

fn client_info() -> ClientInfo {
    ClientInfo {
        name: "Sendrook".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

type Connecting = Pin<Box<dyn Future<Output = Result<(Client, McpServerInfo), McpError>> + Send>>;

/// A server about to be connected: its request prepared (console entry begun, `None`
/// once ended) and its transport made, a stdio server started.
struct Starting {
    rec: Option<Recording>,
    sending: Option<Sending>,
    warnings: Vec<Diagnostic>,
    /// The interpolated spec.
    mcp: Option<McpSpec>,
    connect: Connecting,
    child: Option<Child>,
    /// What history shows as sent: the command line, or the first `POST`.
    sent: SentRequest,
}

impl Starting {
    /// Connects while the client's log lines go to `to` (a session and its record;
    /// `None`: dropped); `None` when `stop` fired.
    async fn connect(
        &mut self,
        stop: &CancellationToken,
        log: &mut mpsc::Receiver<LogLine>,
        mut to: Option<(&Session, &mut Record)>,
    ) -> Option<Result<(Client, McpServerInfo), McpError>> {
        let connected = loop {
            tokio::select! {
                biased;
                () = stop.cancelled() => break None,
                r = &mut self.connect => break Some(r),
                Some(line) = log.recv() => {
                    if let Some((session, record)) = &mut to {
                        session.forward(line, record).await;
                    }
                }
            }
        };
        // Dropping an unfinished handshake drops its transport: stdin closes.
        self.connect = Box::pin(std::future::pending());
        let connected = connected?;
        while let Ok(line) = log.try_recv() {
            if let Some((session, record)) = &mut to {
                session.forward(line, record).await;
            }
        }
        // A server gone before its exit code was read: wait for it (≤ 1 s).
        let connected = match (connected, &mut self.child) {
            (Err(McpError::ServerExited { code: None, stderr }), Some(child)) => {
                let waited = tokio::time::timeout(Duration::from_secs(1), child.wait());
                let code = waited
                    .await
                    .ok()
                    .and_then(|s| s.ok())
                    .and_then(|s| s.code());
                Err(McpError::ServerExited { code, stderr })
            }
            (connected, _) => connected,
        };
        Some(connected)
    }

    /// Ends the console entry: failed with `e`, or cancelled.
    fn fail(&mut self, engine: &Engine, e: Option<&EngineError>) {
        if let Some(rec) = self.rec.take() {
            match e {
                Some(e) => engine.shared.console.finish(rec, Finish::Failed(e)),
                None => engine.shared.console.finish(rec, Finish::Cancelled),
            }
        }
    }

    /// The server answered: ends the console entry and makes the history entry (when
    /// the session records one); `first_sent` = size of the first `POST` (HTTP).
    fn ready(&mut self, engine: &Engine, first_sent: Option<u64>) -> Option<Entry> {
        if self.child.is_none() {
            self.sent.body_size = first_sent.unwrap_or_default();
        }
        let rec = self.rec.take()?;
        let response = Response {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            url: self.sent.url.clone(),
            headers: Vec::new(),
            body: ResponseBody::Memory(Vec::new()),
            encoding: None,
            size: Size::default(),
            timing: Timing::default(),
            redirects: Vec::new(),
            tls: None,
            wire_body: None,
        };
        let keep = (self.sending.as_ref()).map_or(0, |s| s.body_bytes(rec.secrets()));
        let entry = self.sending.take().map(|sending| {
            let head = Head {
                sent: self.sent.clone(),
                status: response.status,
                reason: response.reason.clone(),
                version: response.version,
                headers: Vec::new(),
                timing: Timing::default(),
                warnings: self.warnings.clone(),
            };
            Entry::new(sending, Seen::of(&rec), keep, head)
        });
        let finish = Finish::Completed {
            sent: &self.sent,
            response: &response,
            prefix: &[],
        };
        engine.shared.console.finish(rec, finish);
        entry
    }
}

/// Closes `client` (stdin of a stdio server), then stops its process, if any.
async fn shut(client: Option<&Client>, child: Option<&mut Child>) {
    match child {
        Some(child) => {
            if let Some(client) = client {
                let _ = tokio::time::timeout(process::STEP, client.close()).await;
            }
            process::stop(child).await;
        }
        None => {
            if let Some(client) = client {
                let _ = tokio::time::timeout(HTTP_CLOSE, client.close()).await;
            }
        }
    }
}

impl Engine {
    /// The client of the MCP session open in tab `tab_id` and the request it was
    /// opened for.
    fn mcp_client(&self, tab_id: &str) -> Result<(Arc<Client>, Id), EngineError> {
        let registry = &self.live_sessions;
        match registry.mcp(tab_id) {
            Some(open) => Ok(open),
            None if registry.is_open(tab_id) => Err(EngineError::SendKindUnsupported {
                kind: RequestKind::Mcp,
            }),
            None => Err(EngineError::SessionNotOpen),
        }
    }

    /// The tools, resources or prompts of the MCP session open in tab `tab_id`.
    pub async fn mcp_list(
        &self,
        tab_id: &str,
        kind: McpCallKind,
    ) -> Result<Vec<McpEntry>, EngineError> {
        let (client, _) = self.mcp_client(tab_id)?;
        Ok(client.list(kind).await?)
    }

    /// Runs `call` on the MCP session open in tab `tab_id`; its arguments are
    /// interpolated, then parsed.
    pub async fn mcp_call(
        &self,
        tab_id: &str,
        call: McpCall,
        ctx: &SendContext,
        cancel: CancellationToken,
    ) -> Result<McpCallResult, EngineError> {
        let (client, id) = self.mcp_client(tab_id)?;
        let text = self.mcp_arguments(id, &call, ctx).await?;
        let args = arguments(&text)?;
        Ok(client.call(call.kind, &call.name, args, cancel).await?)
    }

    /// The arguments of `call` interpolated as a send of request `id` would.
    async fn mcp_arguments(
        &self,
        id: Id,
        call: &McpCall,
        ctx: &SendContext,
    ) -> Result<String, EngineError> {
        if !call.arguments.contains("{{") {
            return Ok(call.arguments.clone());
        }
        let files = self.send_files().await?;
        let fills = self.secret_fills(id, ctx, &files, true).await?;
        let mut dynamic = self.dynamic_source();
        let s = self.session().await?;
        let mut request: Request = current(&s, id)?.request;
        let spec = request.mcp.get_or_insert_with(|| McpSpec {
            transport: McpTransport::http(),
            call: None,
            extra: Default::default(),
        });
        spec.call = Some(call.clone());
        let work = Working {
            request,
            local: Default::default(),
        };
        let out = interpolate(
            &s,
            id,
            ctx,
            &files,
            Some(&mut *dynamic),
            &BTreeMap::new(),
            &fills,
            Some(&work),
        )?;
        Ok((out.request.mcp.and_then(|m| m.call)).map_or_else(String::new, |c| c.arguments))
    }

    /// Connects to request `id`'s server, runs its saved call and disconnects.
    pub async fn mcp_once(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<McpOnce, EngineError> {
        let saved = {
            let s = self.session().await?;
            current(&s, id)?.request.mcp.and_then(|m| m.call)
        };
        let call = saved.ok_or(McpError::CallMissing)?;
        let (log, mut lines) = mpsc::channel(LOG_LINES);
        let mut starting = self.mcp_start(id, &ctx, &cancel, None, log).await?;
        // Nobody reads the log of a one-shot call.
        let connected = starting.connect(&cancel, &mut lines, None).await;
        let (client, server) = match connected {
            Some(Ok(connected)) => connected,
            failed => {
                let e = match failed {
                    Some(Err(e)) => Some(EngineError::from(e)),
                    _ => None,
                };
                starting.fail(self, e.as_ref());
                shut(None, starting.child.as_mut()).await;
                return Err(e.unwrap_or(EngineError::from(HttpError::Cancelled)));
            }
        };
        starting.ready(self, None);
        let drain = tokio::spawn(async move { while lines.recv().await.is_some() {} });
        let text = (starting.mcp.as_ref())
            .and_then(|m| m.call.as_ref())
            .map_or("", |c| c.arguments.as_str());
        let result = match arguments(text) {
            Ok(args) => client.call(call.kind, &call.name, args, cancel).await,
            Err(e) => Err(e),
        };
        shut(Some(&client), starting.child.as_mut()).await;
        drop(client);
        drain.abort();
        Ok(McpOnce {
            server,
            call,
            result: result?,
        })
    }

    /// Everything before the handshake: the trust gate of a local command, the send
    /// steps (console entry begun) and the transport; a stdio server is started. A
    /// failure after the console entry began ends it.
    async fn mcp_start(
        &self,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
        tab: Option<&str>,
        log: mpsc::Sender<LogLine>,
    ) -> Result<Starting, EngineError> {
        let stdio = {
            let s = self.session().await?;
            let request = current(&s, id)?.request;
            let stdio = (request.mcp.as_ref())
                .is_some_and(|m| matches!(m.transport, McpTransport::Stdio { .. }));
            if stdio {
                self.command_gate(&s, ctx.untrusted_scripts)?;
            }
            stdio
        };
        let mut p = self.mcp_prepared(id, ctx, cancel, tab).await?;
        let started = match stdio {
            true => self.mcp_spawn(&p).await,
            false => Ok(None),
        };
        let child = match started {
            Ok(started) => started,
            Err(e) => {
                self.shared.console.finish(p.rec, Finish::Failed(&e));
                return Err(e);
            }
        };
        let sending = p.take_sending();
        let timeout = Some(p.request.settings.timeout_ms)
            .filter(|ms| *ms > 0)
            .map_or(NO_TIMEOUT, Duration::from_millis);
        let info = client_info();
        let (connect, child, sent): (Connecting, _, _) = match child {
            Some(mut child) => {
                let (Some(stdin), Some(stdout), Some(stderr)) =
                    (child.stdin.take(), child.stdout.take(), child.stderr.take())
                else {
                    unreachable!("the streams of a server are piped");
                };
                let (transport, incoming) = StdioTransport::new(stdin, stdout, stderr);
                let connect = Client::connect(transport, incoming, info, log, timeout);
                let sent = SentRequest {
                    method: p.request.method.clone(),
                    url: p.request.url.clone(),
                    version: HttpVersion::Http11,
                    headers: Vec::new(),
                    body_size: 0,
                };
                (Box::pin(connect), Some(child), sent)
            }
            None => {
                let (transport, incoming) = HttpTransport::new(p.request.clone(), p.opts.clone());
                let connect = Client::connect(transport, incoming, info, log, timeout);
                (Box::pin(connect), None, http_sent(&p))
            }
        };
        let Prepared {
            rec, warnings, mcp, ..
        } = p;
        Ok(Starting {
            rec: Some(rec),
            sending,
            warnings,
            mcp,
            connect,
            child,
            sent,
        })
    }

    /// The send steps of request `id` up to the transport, console entry begun; no
    /// script runs for an MCP session.
    async fn mcp_prepared(
        &self,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
        tab: Option<&str>,
    ) -> Result<Prepared, EngineError> {
        let files = self.send_files().await?;
        let plan = {
            let s = self.session().await?;
            let plan = chain::plan(&s, id, ctx, &files)?;
            if !plan.prompts.is_empty() {
                return Err(EngineError::PromptRequired(plan.prompts));
            }
            plan
        };
        let scope = SendScope {
            scripts: ScopeScripts::Skip,
            ..SendScope::default()
        };
        let mut parsed = Parsed::default();
        let prepared = self.prepare(
            id,
            ctx,
            &files,
            cancel,
            tab,
            &plan,
            &mut parsed,
            ScriptGate::None,
            &scope,
        );
        match prepared.await? {
            Prepare::Ready(p) => Ok(*p),
            Prepare::Cancelled(_) => Err(EngineError::from(HttpError::Cancelled)),
        }
    }

    /// Starts the stdio server of `p` in the workspace (its `cwd` inside the root unless
    /// the user allows otherwise); `None` for an HTTP server.
    async fn mcp_spawn(&self, p: &Prepared) -> Result<Option<Child>, EngineError> {
        let Some(McpTransport::Stdio {
            command, env, cwd, ..
        }) = p.mcp.as_ref().map(|m| &m.transport)
        else {
            return Ok(None);
        };
        let root = self.session().await?.root.clone();
        let allow = self.user_settings().allow_outside_workspace;
        let argv = split_command(command)?;
        let env: Vec<(String, String)> = (env.iter())
            .filter(|kv| kv.enabled)
            .map(|kv| (kv.key.clone(), kv.value.clone()))
            .collect();
        let dir = match cwd.as_deref().filter(|c| !c.trim().is_empty()) {
            None => root,
            Some(rel) => {
                let mut dir: PathBuf = root.join(rel);
                if !allow {
                    checked(&canonical_root(&root), &mut dir)?;
                }
                dir
            }
        };
        let options = &self.shared.options;
        let path = match (&options.command_path, &options.command_path_fn) {
            (Some(path), _) => Some(path.clone()),
            (None, Some(resolve)) => {
                let resolve = Arc::clone(resolve);
                tokio::task::spawn_blocking(move || resolve())
                    .await
                    .unwrap_or(None)
            }
            (None, None) => None,
        };
        Ok(Some(process::spawn(&argv, &dir, &env, path.as_deref())?))
    }
}

/// The first `POST` of an HTTP server as history shows it: the request's headers and
/// those every message adds.
fn http_sent(p: &Prepared) -> SentRequest {
    let mut headers: Vec<SentHeader> = (p.request.headers.iter())
        .map(|h| SentHeader {
            name: h.name.clone(),
            value: h.value.clone(),
            origin: h.origin.clone(),
        })
        .collect();
    let auto = |name: &str, value: &str| SentHeader {
        name: name.into(),
        value: value.into(),
        origin: HeaderOrigin::auto(),
    };
    headers.push(auto("Accept", "application/json, text/event-stream"));
    headers.push(auto("Content-Type", "application/json"));
    SentRequest {
        method: "POST".into(),
        url: p.request.url.clone(),
        version: HttpVersion::Http11,
        headers,
        body_size: 0,
    }
}

/// Opens the MCP session of request `id` in tab `tab`: the server starts (stdio) and
/// the handshake runs on the engine's runtime; `Ready` or `Closed` tells how it went.
pub(crate) async fn open(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
    events: mpsc::Sender<SessionEvent>,
    cancel: CancellationToken,
) -> Result<SessionHandle, EngineError> {
    let stop = cancel.child_token();
    let (cmds, inbox) = mpsc::channel(16);
    let live = Live {
        cmds,
        stop: stop.clone(),
        request: id,
        mcp: None,
    };
    let registry = &engine.live_sessions;
    let generation = registry.claim(tab, live)?;
    let (log, lines) = mpsc::channel(LOG_LINES);
    let starting = match engine.mcp_start(id, &ctx, &stop, Some(tab), log).await {
        Ok(starting) => starting,
        Err(e) => {
            registry.release(tab, generation);
            return Err(e);
        }
    };
    let session = Session {
        engine: engine.share(),
        tab: tab.to_owned(),
        generation,
        events,
        stop,
    };
    engine.handle.spawn(session.drive(starting, lines, inbox));
    Ok(SessionHandle::new(
        registry.clone(),
        tab.to_owned(),
        generation,
    ))
}

/// The exit code of `child` once it exits; never for an HTTP server.
async fn exit_of(child: &mut Option<Child>) -> Option<i32> {
    match child {
        Some(child) => child.wait().await.ok().and_then(|s| s.code()),
        None => std::future::pending().await,
    }
}

/// One live MCP session, driven on the engine's runtime.
struct Session {
    engine: Engine,
    tab: String,
    generation: u64,
    events: mpsc::Sender<SessionEvent>,
    stop: CancellationToken,
}

/// The history side of a session: its entry once the server answered, before that the
/// lines logged so far; the size of the first line sent (the first `POST`).
#[derive(Default)]
struct Record {
    entry: Option<Entry>,
    early: Vec<(SessionMessage, Bytes)>,
    first_sent: Option<u64>,
}

impl Record {
    fn push(&mut self, m: &SessionMessage, data: &Bytes) {
        if m.dir == MessageDir::Sent && self.first_sent.is_none() {
            self.first_sent = Some(m.size);
        }
        match &mut self.entry {
            Some(entry) => entry.push(m, false, data),
            None => self.early.push((m.clone(), data.clone())),
        }
    }

    fn opened(&mut self, entry: Option<Entry>) {
        self.entry = entry;
        let early = std::mem::take(&mut self.early);
        if let Some(entry) = &mut self.entry {
            for (m, data) in &early {
                entry.push(m, false, data);
            }
        }
    }
}

impl Session {
    async fn emit(&self, e: SessionEvent) {
        // A gone listener drops events.
        let _ = self.events.send(e).await;
    }

    /// Logs a line of the client, adds it to the history record and emits it; nothing
    /// once the tab is no longer this session's.
    async fn forward(&self, line: LogLine, record: &mut Record) {
        let data = Bytes::from(line.raw);
        let registry = &self.engine.live_sessions;
        let Some((seq, at_unix_us)) = registry.log(&self.tab, self.generation, false, &data) else {
            return;
        };
        let preview = cut(&String::from_utf8_lossy(&data), PREVIEW_BYTES).to_owned();
        let m = SessionMessage {
            seq,
            dir: line.dir,
            at_unix_us,
            kind: line.kind,
            preview,
            size: data.len() as u64,
            sse_event: None,
            sse_id: None,
            rpc: line.rpc,
        };
        record.push(&m, &data);
        self.emit(SessionEvent::Message(m)).await;
    }

    async fn drive(
        self,
        mut starting: Starting,
        mut lines: mpsc::Receiver<LogLine>,
        mut cmds: mpsc::Receiver<Cmd>,
    ) {
        let mut record = Record::default();
        let connected = starting
            .connect(&self.stop, &mut lines, Some((&self, &mut record)))
            .await;
        let engine = &self.engine;
        let registry = &engine.live_sessions;
        let (client, by) = match connected {
            Some(Ok((client, server))) => {
                let client = Arc::new(client);
                registry.set_mcp(&self.tab, self.generation, Arc::clone(&client));
                let entry = starting.ready(engine, record.first_sent);
                record.opened(entry);
                self.emit(SessionEvent::Ready { server }).await;
                let by = self
                    .pump(&mut starting.child, &mut lines, &mut cmds, &mut record)
                    .await;
                (Some(client), by)
            }
            failed => {
                let by = match failed {
                    Some(Err(e)) => {
                        let e = EngineError::from(e);
                        starting.fail(engine, Some(&e));
                        CloseBy::Error { error: info(&e) }
                    }
                    _ => {
                        starting.fail(engine, None);
                        CloseBy::Cancelled
                    }
                };
                (None, by)
            }
        };
        registry.release(&self.tab, self.generation);
        // Stopping takes the server's last lines too.
        {
            let closing = shut(client.as_deref(), starting.child.as_mut());
            tokio::pin!(closing);
            loop {
                tokio::select! {
                    biased;
                    () = &mut closing => break,
                    Some(line) = lines.recv() => self.forward(line, &mut record).await,
                }
            }
        }
        while let Ok(line) = lines.try_recv() {
            self.forward(line, &mut record).await;
        }
        drop(client);
        if let Some(entry) = record.entry {
            entry.record(&engine.handle);
        }
        let (code, reason) = (None, None);
        self.emit(SessionEvent::Closed { code, reason, by }).await;
    }

    /// Logs until the session closes, is stopped or its server exits.
    async fn pump(
        &self,
        child: &mut Option<Child>,
        lines: &mut mpsc::Receiver<LogLine>,
        cmds: &mut mpsc::Receiver<Cmd>,
        record: &mut Record,
    ) -> CloseBy {
        loop {
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return CloseBy::Cancelled,
                cmd = cmds.recv() => match cmd {
                    None => return CloseBy::Cancelled,
                    Some((SessionCmd::Close { .. }, reply)) => {
                        let _ = reply.send(Ok(()));
                        return CloseBy::Client;
                    }
                    Some((_, reply)) => {
                        let e = EngineError::SendKindUnsupported { kind: RequestKind::Mcp };
                        let _ = reply.send(Err(e));
                    }
                },
                Some(line) = lines.recv() => self.forward(line, record).await,
                code = exit_of(child) => {
                    let e = EngineError::from(McpError::ServerExited {
                        code,
                        stderr: String::new(),
                    });
                    return CloseBy::Error { error: info(&e) };
                }
            }
        }
    }
}
