//! The CLI side: the stdio bridge to the running app, its probe, the stdio server for a
//! single workspace, and the ports that server uses.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_http::{SendOptions, send_streaming};
use sendrook_mcp::client::PROBE_TIMEOUT;
use sendrook_mcp::error::McpError;
use sendrook_mcp::server::{BoxFuture, Dispatcher, ServerInfo, Tools, VERSION_KEY};
use sendrook_model::{
    HeaderOrigin, RawLang, RequestSettings, ResolvedBody, ResolvedHeader, ResolvedRequest,
};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::mpsc;

use crate::tools::{Decision, PermissionAsk, PermissionAsker, Workspaces};

/// JSON-RPC code of the answer the bridge gives itself when the app gives none.
const INTERNAL_ERROR: i64 = -32603;
/// Stdin lines read ahead of the bridge.
const LINES_AHEAD: usize = 64;
/// A request any server answers without a session or a client name.
const PROBE: &str = r#"{"jsonrpc":"2.0","id":0,"method":"ping"}"#;

/// Forwards stdin lines to the app's server on `port` and writes its answers to stdout.
pub fn bridge_blocking(
    port: u16,
    token: &str,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<(), EngineError> {
    let app = App::new(port, token);
    runtime()?.block_on(async {
        app.probe().await?;
        app.bridge(read_lines(input), output).await;
        Ok(())
    })
}

/// Checks that the app's server answers on `port` and accepts `token`.
pub fn probe_blocking(port: u16, token: &str) -> Result<(), EngineError> {
    let app = App::new(port, token);
    runtime()?.block_on(app.probe())
}

fn runtime() -> Result<tokio::runtime::Runtime, EngineError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(EngineError::Runtime)
}

/// Reads `input` on a thread of its own, so a cancel line arrives while a `POST` runs.
fn read_lines(input: impl BufRead + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(LINES_AHEAD);
    std::thread::spawn(move || {
        for line in input.lines() {
            let Ok(line) = line else { break };
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// The legacy session the `initialize` line opened.
struct Legacy {
    session: Option<String>,
    version: String,
}

/// What the app answered to one `POST`.
struct Answer {
    status: u16,
    session: Option<String>,
    body: Vec<u8>,
}

/// The app's server at `127.0.0.1:<port>/mcp` with the bearer token.
struct App {
    port: u16,
    base: ResolvedRequest,
    opts: SendOptions,
}

impl App {
    fn new(port: u16, token: &str) -> Self {
        let base = ResolvedRequest {
            method: "POST".into(),
            url: format!("http://127.0.0.1:{port}/mcp"),
            params: Vec::new(),
            headers: header_list(vec![("Authorization", format!("Bearer {token}"))]),
            disabled_auto_headers: Vec::new(),
            body: ResolvedBody::None,
            settings: RequestSettings::default().effective(),
            auth: Default::default(),
        };
        Self {
            port,
            base,
            opts: SendOptions::default(),
        }
    }

    fn unreachable(&self) -> EngineError {
        EngineError::McpServerAppUnreachable { port: self.port }
    }

    /// Pings the app; no answer within [`PROBE_TIMEOUT`] counts as an unreachable app.
    async fn probe(&self) -> Result<(), EngineError> {
        let cancel = CancellationToken::new();
        let ping = self.post(Vec::new(), PROBE.to_owned(), cancel.clone());
        match tokio::time::timeout(PROBE_TIMEOUT, ping).await {
            Ok(answer) => answer.map(drop),
            Err(_) => {
                cancel.cancel();
                Err(self.unreachable())
            }
        }
    }

    /// Posts `body` with `extra` headers; `401` is a rejected token, no answer an
    /// unreachable app.
    async fn post(
        &self,
        extra: Vec<(&'static str, String)>,
        body: String,
        cancel: CancellationToken,
    ) -> Result<Answer, EngineError> {
        let mut req = self.base.clone();
        req.headers.extend(header_list(extra));
        req.body = ResolvedBody::Raw {
            lang: RawLang::Json,
            text: body,
        };
        let mut answer = send_streaming(&req, &self.opts, cancel)
            .await
            .map_err(|_| self.unreachable())?;
        let status = answer.head.status;
        if status == 401 {
            return Err(EngineError::McpServerTokenRejected);
        }
        let session = answer
            .head
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("mcp-session-id"))
            .map(|(_, value)| value.clone());
        let mut body = Vec::new();
        while let Some(chunk) = answer.chunks.recv().await {
            body.extend_from_slice(&chunk.map_err(|_| self.unreachable())?);
        }
        Ok(Answer {
            status,
            session,
            body,
        })
    }

    /// Forwards every line until `lines` ends and every request has its answer.
    async fn bridge(&self, mut lines: mpsc::Receiver<String>, mut output: impl Write) {
        let mut legacy: Option<Legacy> = None;
        let mut flying: HashMap<String, CancellationToken> = HashMap::new();
        let mut posts: FuturesUnordered<BoxFuture<'_, Posted>> = FuturesUnordered::new();
        let mut open = true;
        loop {
            if !open && posts.is_empty() {
                return;
            }
            let written = tokio::select! {
                Some((id, token, result)) = posts.next(), if !posts.is_empty() => {
                    if token.is_cancelled() {
                        continue;
                    }
                    flying.remove(&key(&id));
                    write_answer(&mut output, Some(&id), result)
                }
                line = lines.recv(), if open => {
                    let Some(line) = line else {
                        open = false;
                        continue;
                    };
                    if line.trim().is_empty() {
                        continue;
                    }
                    let value: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                    let method = value["method"].as_str().unwrap_or_default();
                    let id = value.get("id").filter(|_| !method.is_empty()).cloned();
                    if method == "notifications/cancelled"
                        && let Some(token) = flying.remove(&key(&value["params"]["requestId"]))
                    {
                        token.cancel();
                    }
                    let extra = headers(&value, legacy.as_ref());
                    match id {
                        Some(id) if method != "initialize" => {
                            let token = CancellationToken::new();
                            flying.insert(key(&id), token.clone());
                            let post = self.post(extra, line, token.clone());
                            posts.push(Box::pin(async move { (id, token, post.await) }));
                            Ok(())
                        }
                        id => {
                            let result = self.post(extra, line, CancellationToken::new()).await;
                            if let Ok(answer) = &result
                                && method == "initialize"
                                && let Some(version) = opened_version(&answer.body)
                            {
                                legacy = Some(Legacy {
                                    session: answer.session.clone(),
                                    version,
                                });
                            }
                            if id.is_none() && !method.is_empty() {
                                // A notification never gets an answer.
                                Ok(())
                            } else {
                                write_answer(&mut output, id.as_ref(), result)
                            }
                        }
                    }
                }
            };
            if written.is_err() {
                return;
            }
        }
    }
}

/// A request id, its cancel and what its `POST` gave.
type Posted = (Value, CancellationToken, Result<Answer, EngineError>);

/// Key of a request id in the requests in flight.
fn key(id: &Value) -> String {
    id.to_string()
}

fn header_list(pairs: Vec<(&'static str, String)>) -> Vec<ResolvedHeader> {
    pairs
        .into_iter()
        .map(|(name, value)| ResolvedHeader {
            name: name.to_owned(),
            value,
            origin: HeaderOrigin::auto(),
        })
        .collect()
}

/// The headers of a line: method and name from its body, the version from its `_meta`
/// (modern) or from the legacy session, which also gives the session id.
fn headers(value: &Value, legacy: Option<&Legacy>) -> Vec<(&'static str, String)> {
    let mut out = vec![("Accept", "application/json, text/event-stream".to_owned())];
    let method = value["method"].as_str();
    if let Some(method) = method {
        out.push(("Mcp-Method", method.to_owned()));
        let params = &value["params"];
        let name = match method {
            "tools/call" | "prompts/get" => params["name"].as_str(),
            "resources/read" => params["uri"].as_str(),
            _ => None,
        };
        if let Some(name) = name {
            out.push(("Mcp-Name", name.to_owned()));
        }
    }
    if let Some(version) = value["params"]["_meta"][VERSION_KEY].as_str() {
        out.push(("MCP-Protocol-Version", version.to_owned()));
    } else if let Some(legacy) = legacy.filter(|_| method != Some("initialize")) {
        out.push(("MCP-Protocol-Version", legacy.version.clone()));
        if let Some(session) = &legacy.session {
            out.push(("Mcp-Session-Id", session.clone()));
        }
    }
    out
}

/// The version an `initialize` answer agreed on.
fn opened_version(body: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(body).ok()?;
    value["result"]["protocolVersion"]
        .as_str()
        .map(str::to_owned)
}

/// Writes the answer to the line with `id` as one JSON line: the app's JSON as is, an
/// error status without JSON or a failed `POST` as an internal error (a notification
/// gets nothing).
fn write_answer(
    output: &mut impl Write,
    id: Option<&Value>,
    result: Result<Answer, EngineError>,
) -> std::io::Result<()> {
    let message = match result {
        Ok(answer) => match serde_json::from_slice::<Value>(&answer.body) {
            Ok(value) => Some(value),
            Err(_) if answer.status >= 400 => id.map(|id| {
                let error = McpError::HttpStatus {
                    status: answer.status,
                };
                internal_error(id, error.code(), error.args(), error.to_string())
            }),
            Err(_) => None,
        },
        Err(error) => {
            id.map(|id| internal_error(id, error.code(), error.args(), error.to_string()))
        }
    };
    let Some(message) = message else {
        return Ok(());
    };
    let mut line = message.to_string();
    line.push('\n');
    output.write_all(line.as_bytes())?;
    output.flush()
}

fn internal_error(
    id: &Value,
    code: &str,
    args: BTreeMap<String, String>,
    message: String,
) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": INTERNAL_ERROR,
            "message": message,
            "data": {"code": code, "args": args},
        },
    })
}

/// Serves `tools` over stdio until `input` ends.
pub fn serve_stdio_blocking(
    tools: Arc<dyn Tools>,
    input: impl BufRead + Send,
    output: impl Write + Send,
) -> std::io::Result<()> {
    let info = ServerInfo {
        name: "sendrook".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        instructions: None,
    };
    let dispatcher = Dispatcher::new(tools, info, Box::new(crate::token::session_id));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, rx) = mpsc::channel(LINES_AHEAD);
    std::thread::scope(|scope| {
        scope.spawn(move || pump(input, tx));
        let reader = tokio::io::BufReader::new(Chunks {
            rx,
            chunk: Vec::new(),
            at: 0,
        });
        rt.block_on(dispatcher.serve_lines(reader, SyncWriter(output), CancellationToken::new()))
    })
}

/// Sends what `input` reads, chunk by chunk, until it ends or the receiver is gone.
fn pump(mut input: impl BufRead, tx: mpsc::Sender<Vec<u8>>) {
    loop {
        let chunk = match input.fill_buf() {
            Ok([]) => return,
            Ok(buf) => buf.to_vec(),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        input.consume(chunk.len());
        if tx.blocking_send(chunk).is_err() {
            return;
        }
    }
}

/// The chunks [`pump`] sends, as an async reader that ends with the channel.
struct Chunks {
    rx: mpsc::Receiver<Vec<u8>>,
    chunk: Vec<u8>,
    at: usize,
}

impl AsyncRead for Chunks {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        while self.at == self.chunk.len() {
            match self.rx.poll_recv(cx) {
                Poll::Ready(Some(chunk)) => {
                    self.chunk = chunk;
                    self.at = 0;
                }
                Poll::Ready(None) => return Poll::Ready(Ok(())),
                Poll::Pending => return Poll::Pending,
            }
        }
        let n = buf.remaining().min(self.chunk.len() - self.at);
        let at = self.at;
        buf.put_slice(&self.chunk[at..at + n]);
        self.at += n;
        Poll::Ready(Ok(()))
    }
}

/// A blocking writer as an async one: each line is small and goes straight out.
struct SyncWriter<W>(W);

// Never pinned structurally: the writer is only used through `&mut`.
impl<W> Unpin for SyncWriter<W> {}

impl<W: Write> AsyncWrite for SyncWriter<W> {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Poll::Ready(self.get_mut().0.write(buf))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(self.get_mut().0.flush())
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(self.get_mut().0.flush())
    }
}

/// An asker with no one to ask: every send is `Unavailable`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoAsker;

impl PermissionAsker for NoAsker {
    fn ask(&self, _ask: PermissionAsk, _cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        Box::pin(async { Decision::Unavailable })
    }
}

/// The one workspace the CLI opened, with its engine.
pub struct OneWorkspace {
    root: PathBuf,
    engine: Arc<Engine>,
}

impl OneWorkspace {
    pub fn new(root: PathBuf, engine: Arc<Engine>) -> Self {
        Self { root, engine }
    }
}

impl Workspaces for OneWorkspace {
    fn trusted(&self) -> Vec<PathBuf> {
        vec![self.root.clone()]
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        let found = (root == self.root).then(|| Arc::clone(&self.engine));
        let id = root.display().to_string();
        Box::pin(async move { found.ok_or(EngineError::McpServerNotFound { id }) })
    }
}

#[cfg(test)]
mod tests;
