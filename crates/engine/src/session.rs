//! Live WebSocket and SSE sessions of request tabs.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use sendrook_http::{HttpError, Io, ws};
use sendrook_model::{
    CloseBy, Diagnostic, ErrorInfo, Id, MessageBody, MessageDir, MessageFormat, MessageKind,
    OutgoingMessage, RequestKind, Response, ResponseBody, SendContext, SessionCmd, SessionEvent,
    SessionHandshake, SessionMessage, Size,
};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::error::{CapacityError, Error as WsError};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_util::bytes::Bytes;
use tokio_util::sync::CancellationToken;

use crate::chain::{self, Parsed};
use crate::console::Finish;
use crate::cookies;
use crate::drafts::current;
use crate::scripts::Blocks;
use crate::send::{Prepare, SendScope};
use crate::vars::ancestry_of;
use crate::{Engine, EngineError};

/// Longest `preview` of a logged message, in bytes.
pub const PREVIEW_BYTES: usize = 65_536;
/// Messages a tab's log keeps (the oldest go first).
pub const LOG_MAX_MESSAGES: usize = 5_000;
/// Bytes a tab's log keeps (the oldest go first).
pub const LOG_MAX_BYTES: usize = 32 * 1024 * 1024;
/// Longest body [`Engine::session_message`] returns, in bytes.
pub const MESSAGE_MAX_BYTES: usize = 2 * 1024 * 1024;
/// Waits between WebSocket reconnect attempts, in seconds; the last one repeats.
const BACKOFF_S: [u64; 6] = [1, 2, 4, 8, 16, 30];

type Ws = WebSocketStream<Box<dyn Io>>;
type Cmd = (SessionCmd, oneshot::Sender<Result<(), EngineError>>);

/// One logged message: its raw bytes.
struct Entry {
    seq: u64,
    binary: bool,
    data: Bytes,
}

/// What a tab keeps: its live session, if any, and its message log.
#[derive(Default)]
struct Tab {
    /// The session that owns this tab (the latest open).
    generation: u64,
    live: Option<Live>,
    log: VecDeque<Entry>,
    log_bytes: usize,
    last_seq: u64,
    last_us: u64,
}

struct Live {
    cmds: mpsc::Sender<Cmd>,
    stop: CancellationToken,
}

#[derive(Default)]
struct State {
    tabs: HashMap<String, Tab>,
    generations: u64,
}

/// The live sessions of this engine, by tab.
#[derive(Clone, Default)]
pub(crate) struct Registry(Arc<Mutex<State>>);

impl Registry {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends every live session (another workspace was opened).
    pub(crate) fn close_all(&self) {
        for live in self.state().tabs.values().filter_map(|t| t.live.as_ref()) {
            live.stop.cancel();
        }
    }

    /// Claims `tab` for a new session; its log starts empty, `seq` keeps growing.
    fn claim(&self, tab: &str, live: Live) -> Result<u64, EngineError> {
        let mut state = self.state();
        state.generations += 1;
        let generation = state.generations;
        let t = state.tabs.entry(tab.to_owned()).or_default();
        if t.live.is_some() {
            return Err(EngineError::SessionBusy);
        }
        t.generation = generation;
        t.live = Some(live);
        t.log.clear();
        t.log_bytes = 0;
        Ok(generation)
    }

    /// The session `generation` of `tab` ended; a tab that never logged is dropped.
    fn release(&self, tab: &str, generation: u64) {
        let mut state = self.state();
        let Some(t) = state
            .tabs
            .get_mut(tab)
            .filter(|t| t.generation == generation)
        else {
            return;
        };
        t.live = None;
        if t.last_seq == 0 {
            state.tabs.remove(tab);
        }
    }

    fn cmds(&self, tab: &str, generation: u64) -> Option<mpsc::Sender<Cmd>> {
        let state = self.state();
        let t = state.tabs.get(tab).filter(|t| t.generation == generation)?;
        t.live.as_ref().map(|l| l.cmds.clone())
    }

    /// Logs a message of session `generation` of `tab`: its `seq` and time.
    fn log(&self, tab: &str, generation: u64, binary: bool, data: &Bytes) -> (u64, u64) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as u64);
        let mut state = self.state();
        let Some(t) = state
            .tabs
            .get_mut(tab)
            .filter(|t| t.generation == generation)
        else {
            return (0, now);
        };
        t.last_seq += 1;
        t.last_us = t.last_us.max(now);
        t.log.push_back(Entry {
            seq: t.last_seq,
            binary,
            data: data.clone(),
        });
        t.log_bytes += data.len();
        while t.log.len() > LOG_MAX_MESSAGES || t.log_bytes > LOG_MAX_BYTES {
            let Some(old) = t.log.pop_front() else { break };
            t.log_bytes -= old.data.len();
        }
        (t.last_seq, t.last_us)
    }
}

/// Sends on and closes one live session.
#[derive(Clone)]
pub struct SessionHandle {
    registry: Registry,
    tab: String,
    generation: u64,
}

impl SessionHandle {
    pub async fn send(&self, m: OutgoingMessage) -> Result<(), EngineError> {
        self.call(SessionCmd::Send(m)).await
    }

    /// Closes with `code` (default 1000) and `reason`; 1005, 1006 and 1015 are refused.
    pub async fn close(
        &self,
        code: Option<u16>,
        reason: Option<String>,
    ) -> Result<(), EngineError> {
        if let Some(code @ (1005 | 1006 | 1015)) = code {
            self.cmds()?;
            return Err(EngineError::SessionCloseCodeInvalid { code });
        }
        self.call(SessionCmd::Close { code, reason }).await
    }

    fn cmds(&self) -> Result<mpsc::Sender<Cmd>, EngineError> {
        (self.registry.cmds(&self.tab, self.generation)).ok_or(EngineError::SessionNotOpen)
    }

    async fn call(&self, cmd: SessionCmd) -> Result<(), EngineError> {
        let (reply, done) = oneshot::channel();
        let sent = self.cmds()?.send((cmd, reply)).await;
        sent.map_err(|_| EngineError::SessionNotOpen)?;
        done.await.unwrap_or(Err(EngineError::SessionNotOpen))
    }
}

/// The frame of an outgoing message: JSON checked, binary decoded from base64.
fn frame(m: OutgoingMessage) -> Result<Message, EngineError> {
    let message = match m.format {
        MessageFormat::Text => Message::text(m.text),
        MessageFormat::Json => {
            serde_json::from_str::<serde_json::Value>(&m.text).map_err(|e| {
                EngineError::WsJsonInvalid {
                    line: e.line(),
                    column: e.column(),
                }
            })?;
            Message::text(m.text)
        }
        MessageFormat::Binary => {
            let bytes =
                (STANDARD.decode(m.text.trim())).map_err(|_| EngineError::WsBinaryInvalid)?;
            Message::binary(bytes)
        }
    };
    let bytes = message.len();
    if bytes > ws::MAX_MESSAGE_BYTES {
        return Err(EngineError::WsMessageTooLarge {
            bytes: bytes as u64,
            max: ws::MAX_MESSAGE_BYTES as u64,
        });
    }
    Ok(message)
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

/// Text (cut to `max` bytes) or base64 of the leading bytes that encode within `max`,
/// and how many bytes of `data` it shows.
fn shown(binary: bool, data: &[u8], max: usize) -> (String, usize) {
    match binary {
        true => {
            let part = &data[..data.len().min(max / 4 * 3)];
            (STANDARD.encode(part), part.len())
        }
        false => {
            let text = cut(&String::from_utf8_lossy(data), max).to_owned();
            let len = text.len().min(data.len());
            (text, len)
        }
    }
}

/// How a session's read/write loop ended.
enum End {
    Closed(Option<u16>, Option<String>, CloseBy),
    /// The connection was lost without a close frame.
    Dropped,
}

/// One live WebSocket session, driven on the engine's runtime.
struct Run {
    engine: Engine,
    tab: String,
    generation: u64,
    id: Id,
    ctx: SendContext,
    events: mpsc::Sender<SessionEvent>,
    stop: CancellationToken,
    reconnect: bool,
    ping: Option<Duration>,
}

impl Run {
    async fn emit(&self, e: SessionEvent) {
        // Full channel: wait (backpressure to the socket); a gone listener drops events.
        let _ = self.events.send(e).await;
    }

    async fn message(&self, dir: MessageDir, kind: MessageKind, binary: bool, data: Bytes) {
        let registry = &self.engine.live_sessions;
        let (seq, at_unix_us) = registry.log(&self.tab, self.generation, binary, &data);
        let m = SessionMessage {
            seq,
            dir,
            at_unix_us,
            kind,
            preview: shown(binary, &data, PREVIEW_BYTES).0,
            size: data.len() as u64,
            sse_event: None,
            sse_id: None,
        };
        self.emit(SessionEvent::Message(m)).await;
    }

    async fn note(&self, kind: MessageKind) {
        self.message(MessageDir::Info, kind, false, Bytes::new())
            .await;
    }

    async fn drive(
        self,
        mut ws: Ws,
        mut handshake: SessionHandshake,
        mut cmds: mpsc::Receiver<Cmd>,
    ) {
        let (code, reason, by) = loop {
            self.emit(SessionEvent::Open { handshake }).await;
            self.note(MessageKind::Open).await;
            match self.pump(&mut ws, &mut cmds).await {
                End::Closed(code, reason, by) => break (code, reason, by),
                End::Dropped if self.reconnect => match self.redial(&mut cmds).await {
                    Ok((next, shake)) => (ws, handshake) = (next, shake),
                    Err(end) => break end,
                },
                End::Dropped => break (None, None, CloseBy::Server),
            }
        };
        drop(ws);
        self.engine
            .live_sessions
            .release(&self.tab, self.generation);
        self.note(MessageKind::Close).await;
        self.emit(SessionEvent::Closed { code, reason, by }).await;
    }

    /// Reconnects after a lost connection, backing off 1, 2, 4 … 30 s, until it opens,
    /// the user disconnects or the session is cancelled.
    async fn redial(
        &self,
        cmds: &mut mpsc::Receiver<Cmd>,
    ) -> Result<(Ws, SessionHandshake), (Option<u16>, Option<String>, CloseBy)> {
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let delay_s = BACKOFF_S[(attempt as usize - 1).min(BACKOFF_S.len() - 1)];
            let delay_ms = delay_s * 1000;
            self.emit(SessionEvent::Reconnecting { attempt, delay_ms })
                .await;
            self.note(MessageKind::Reconnect).await;
            let wait = tokio::time::sleep(Duration::from_millis(delay_ms));
            tokio::pin!(wait);
            loop {
                tokio::select! {
                    biased;
                    () = self.stop.cancelled() => return Err((None, None, CloseBy::Cancelled)),
                    cmd = cmds.recv() => match cmd {
                        Some((SessionCmd::Close { .. }, reply)) => {
                            let _ = reply.send(Ok(()));
                            return Err((None, None, CloseBy::Client));
                        }
                        Some((SessionCmd::Send(_), reply)) => {
                            let _ = reply.send(Err(EngineError::SessionNotOpen));
                        }
                        None => return Err((None, None, CloseBy::Cancelled)),
                    },
                    () = &mut wait => break,
                }
            }
            let opened = self
                .engine
                .connect(&self.tab, self.id, &self.ctx, &self.stop);
            match opened.await {
                Ok(open) => return Ok(open),
                Err(_) if self.stop.is_cancelled() => {
                    return Err((None, None, CloseBy::Cancelled));
                }
                Err(_) => {}
            }
        }
    }

    /// Reads and writes until the session closes or the connection is lost.
    async fn pump(&self, ws: &mut Ws, cmds: &mut mpsc::Receiver<Cmd>) -> End {
        let mut pings =
            (self.ping).map(|p| tokio::time::interval_at(tokio::time::Instant::now() + p, p));
        loop {
            let tick = async {
                match &mut pings {
                    Some(p) => {
                        p.tick().await;
                    }
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return End::Closed(None, None, CloseBy::Cancelled),
                cmd = cmds.recv() => match cmd {
                    None => return End::Closed(None, None, CloseBy::Cancelled),
                    Some((SessionCmd::Send(m), reply)) => {
                        let message = match frame(m) {
                            Ok(message) => message,
                            Err(e) => {
                                let _ = reply.send(Err(e));
                                continue;
                            }
                        };
                        let (kind, binary) = match &message {
                            Message::Binary(_) => (MessageKind::Binary, true),
                            _ => (MessageKind::Text, false),
                        };
                        let data = message.clone().into_data();
                        if ws.send(message).await.is_err() {
                            let _ = reply.send(Err(EngineError::SessionNotOpen));
                            return End::Dropped;
                        }
                        self.message(MessageDir::Sent, kind, binary, data).await;
                        let _ = reply.send(Ok(()));
                    }
                    Some((SessionCmd::Close { code, reason }, reply)) => {
                        let code = code.unwrap_or(1000);
                        let text = reason.clone().unwrap_or_default();
                        let data = Bytes::from(text.clone());
                        let close = CloseFrame {
                            code: CloseCode::from(code),
                            reason: text.into(),
                        };
                        let _ = ws.close(Some(close)).await;
                        self.message(MessageDir::Sent, MessageKind::Close, false, data).await;
                        let _ = reply.send(Ok(()));
                        // The server's close reply, briefly.
                        let drain = async { while let Some(Ok(_)) = ws.next().await {} };
                        let _ = tokio::time::timeout(Duration::from_secs(1), drain).await;
                        return End::Closed(Some(code), reason, CloseBy::Client);
                    }
                },
                () = tick => {
                    if ws.send(Message::Ping(Bytes::new())).await.is_err() {
                        return End::Dropped;
                    }
                    self.message(MessageDir::Sent, MessageKind::Ping, true, Bytes::new()).await;
                }
                read = ws.next() => match read {
                    Some(Ok(Message::Text(t))) => {
                        let data = Bytes::from(t);
                        self.message(MessageDir::Received, MessageKind::Text, false, data).await;
                    }
                    Some(Ok(Message::Binary(b))) => {
                        self.message(MessageDir::Received, MessageKind::Binary, true, b).await;
                    }
                    Some(Ok(Message::Ping(b))) => {
                        self.message(MessageDir::Received, MessageKind::Ping, true, b).await;
                    }
                    Some(Ok(Message::Pong(b))) => {
                        self.message(MessageDir::Received, MessageKind::Pong, true, b).await;
                    }
                    Some(Ok(Message::Close(frame))) => {
                        let (code, reason) = match frame {
                            Some(f) => (Some(u16::from(f.code)), f.reason.to_string()),
                            None => (None, String::new()),
                        };
                        let data = Bytes::from(reason.clone());
                        self.message(MessageDir::Received, MessageKind::Close, false, data).await;
                        // Sends the close reply tungstenite queued.
                        let _ = ws.flush().await;
                        let reason = Some(reason).filter(|r| !r.is_empty());
                        return End::Closed(code, reason, CloseBy::Server);
                    }
                    Some(Ok(Message::Frame(_))) => {}
                    Some(Err(WsError::Capacity(CapacityError::MessageTooLong { size, max_size }))) => {
                        let close = CloseFrame {
                            code: CloseCode::Size,
                            reason: String::new().into(),
                        };
                        let _ = ws.close(Some(close)).await;
                        let e = EngineError::WsMessageTooLarge {
                            bytes: size as u64,
                            max: max_size as u64,
                        };
                        return End::Closed(None, None, CloseBy::Error { error: info(&e) });
                    }
                    Some(Err(_)) | None => return End::Dropped,
                },
            }
        }
    }
}

impl Engine {
    /// Opens a session for request `id` in tab `tab_id`; its events go to `events`.
    pub async fn open_session(
        &self,
        tab_id: &str,
        id: Id,
        ctx: SendContext,
        events: mpsc::Sender<SessionEvent>,
        cancel: CancellationToken,
    ) -> Result<SessionHandle, EngineError> {
        let request = self.request(id).await?.request;
        if request.kind != RequestKind::Websocket {
            return Err(EngineError::SendKindUnsupported { kind: request.kind });
        }
        let realtime = request.realtime.unwrap_or_default();
        let stop = cancel.child_token();
        let (cmds, inbox) = mpsc::channel(16);
        let live = Live {
            cmds,
            stop: stop.clone(),
        };
        let generation = self.live_sessions.claim(tab_id, live)?;
        let engine = self.share();
        let tab = tab_id.to_owned();
        let opening = self.handle.spawn(async move {
            let opened = engine.connect(&tab, id, &ctx, &stop).await;
            (engine, tab, ctx, stop, opened)
        });
        let (engine, tab, ctx, stop, opened) = match opening.await {
            Ok(done) => done,
            Err(e) => {
                self.live_sessions.release(tab_id, generation);
                return Err(EngineError::Internal(e.to_string()));
            }
        };
        let (ws, handshake) = match opened {
            Ok(open) => open,
            Err(e) => {
                self.live_sessions.release(tab_id, generation);
                return Err(e);
            }
        };
        let run = Run {
            engine,
            tab: tab.clone(),
            generation,
            id,
            ctx,
            events,
            stop,
            reconnect: realtime.reconnect.unwrap_or(false),
            ping: (realtime.ping_interval_s)
                .filter(|s| *s > 0)
                .map(|s| Duration::from_secs(s.into())),
        };
        self.handle.spawn(run.drive(ws, handshake, inbox));
        Ok(SessionHandle {
            registry: self.live_sessions.clone(),
            tab,
            generation,
        })
    }

    /// One handshake of `id`: the send pipeline up to the transport, then the upgrade
    /// (one console entry, finished when it opens or fails).
    async fn connect(
        &self,
        tab: &str,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
    ) -> Result<(Ws, SessionHandshake), EngineError> {
        let files = self.send_files().await?;
        let (plan, gate, assertions) = {
            let s = self.session().await?;
            let plan = chain::plan(&s, id, ctx, &files)?;
            if !plan.prompts.is_empty() {
                return Err(EngineError::PromptRequired(plan.prompts));
            }
            let request = current(&s, id)?.request;
            let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
            let blocks = Blocks::of(&anc, &request).count();
            let gate = self.gate(&s, blocks, ctx.untrusted_scripts)?;
            (plan, gate, !request.assertions.is_empty())
        };
        let mut parsed = Parsed::default();
        let scope = SendScope::default();
        let prepared = self
            .prepare(
                id,
                ctx,
                &files,
                cancel,
                Some(tab),
                &plan,
                &mut parsed,
                gate,
                &scope,
            )
            .await?;
        let p = match prepared {
            Prepare::Ready(p) => *p,
            Prepare::Cancelled(_) => return Err(EngineError::from(HttpError::Cancelled)),
        };
        let console = &self.shared.console;
        let mut warnings = p.warnings.clone();
        if p.has_post_scripts() || assertions {
            let skipped = Diagnostic::new(
                "session.post_skipped",
                "post-response scripts and assertions do not run on a live session",
            );
            console.warn(p.rec.id(), skipped.clone());
            warnings.push(skipped);
        }
        let upgraded = sendrook_http::connect_upgrade(&p.request, &p.opts, cancel.clone()).await;
        cookies::after_send(self, p.jar.as_ref()).await;
        let up = match upgraded {
            Ok(up) => up,
            Err(e) => {
                let cancelled = matches!(e, HttpError::Cancelled);
                let e = p.hide(e);
                match cancelled {
                    true => console.finish(p.rec, Finish::Cancelled),
                    false => console.finish(p.rec, Finish::Failed(&e)),
                }
                return Err(e);
            }
        };
        let response = Response {
            status: up.head.status,
            reason: up.head.reason.clone(),
            version: up.head.version,
            url: up.sent.url.clone(),
            headers: up.head.headers.clone(),
            body: ResponseBody::Memory(Vec::new()),
            encoding: None,
            size: Size::default(),
            timing: up.timing.clone(),
            redirects: Vec::new(),
            tls: up.tls_info.clone(),
            wire_body: None,
        };
        let finish = Finish::Completed {
            sent: &up.sent,
            response: &response,
            prefix: &[],
        };
        console.finish(p.rec, finish);
        let subprotocol = (up.head.headers.iter())
            .find(|(n, _)| n.eq_ignore_ascii_case("sec-websocket-protocol"))
            .map(|(_, v)| v.trim().to_owned());
        let config = WebSocketConfig::default()
            .max_message_size(Some(ws::MAX_MESSAGE_BYTES))
            .max_frame_size(Some(ws::MAX_FRAME_BYTES));
        let stream = WebSocketStream::from_partially_read(
            up.io,
            up.leftover.to_vec(),
            Role::Client,
            Some(config),
        )
        .await;
        let handshake = SessionHandshake {
            sent: up.sent,
            status: up.head.status,
            reason: up.head.reason,
            headers: up.head.headers,
            timing: up.timing,
            tls: up.tls_info,
            subprotocol,
            warnings,
        };
        Ok((stream, handshake))
    }

    /// Full body of logged message `seq` of tab `tab_id`.
    pub fn session_message(&self, tab_id: &str, seq: u64) -> Result<MessageBody, EngineError> {
        let state = self.live_sessions.state();
        let tab = state.tabs.get(tab_id).ok_or(EngineError::SessionNotOpen)?;
        let entry = (tab.log.iter())
            .find(|e| e.seq == seq)
            .ok_or(EngineError::SessionMessageNotFound { seq })?;
        let (data, shown_bytes) = shown(entry.binary, &entry.data, MESSAGE_MAX_BYTES);
        Ok(MessageBody {
            format: match entry.binary {
                true => MessageFormat::Binary,
                false => MessageFormat::Text,
            },
            data,
            size: entry.data.len() as u64,
            truncated: shown_bytes < entry.data.len(),
        })
    }

    /// Empties the message log of tab `tab_id`.
    pub fn clear_session_log(&self, tab_id: &str) -> Result<(), EngineError> {
        let mut state = self.live_sessions.state();
        let tab = state
            .tabs
            .get_mut(tab_id)
            .ok_or(EngineError::SessionNotOpen)?;
        tab.log.clear();
        tab.log_bytes = 0;
        Ok(())
    }

    /// Ends the live session of tab `tab_id`, if any, and drops its log.
    pub fn forget_session(&self, tab_id: &str) {
        let gone = self.live_sessions.state().tabs.remove(tab_id);
        if let Some(live) = gone.and_then(|t| t.live) {
            live.stop.cancel();
        }
    }
}
