//! Live WebSocket, SSE, gRPC and MCP sessions of request tabs. The gRPC and MCP
//! drivers (`crate::grpc`, `crate::mcp`) use the `Registry` API: `claim`, `cmds`,
//! `log`, `release` and `mcp`.

mod dialect;
mod graphql_ws;
pub(crate) mod history;
mod mqtt;
mod socketio;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::mcp::McpLive;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use sendrook_http::sse::{MAX_EVENT_BYTES, Parser, SseEvent};
use sendrook_http::{HttpError, Io, ResponseHead, ws};
use sendrook_model::{
    Auth, CloseBy, Diagnostic, ErrorInfo, GraphqlWsProtocol, HeaderOrigin, HeaderOriginKind,
    HttpVersion, Id, MessageBody, MessageDir, MessageFormat, MessageKind, MqttPublish,
    MqttSubscribe, OutgoingMessage, RequestKind, ResolvedHeader, Response, ResponseBody,
    SendContext, SentRequest, SessionCmd, SessionEvent, SessionHandshake, SessionMessage, SioEmit,
    Size, Timing, TlsInfo, WireAuth,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::error::{CapacityError, Error as WsError};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_util::bytes::{Bytes, BytesMut};
use tokio_util::sync::CancellationToken;

use crate::chain::{self, Parsed};
use crate::console::Finish;
use crate::cookies;
use crate::drafts::current;
use crate::history::{Ended, Seen};
use crate::scripts::Blocks;
use crate::send::Prepared;
use crate::send::{Prepare, SendScope};
use crate::vars::ancestry_of;
use crate::{Engine, EngineError};
use dialect::{Dialect, Kind};
use graphql_ws::GqlState;
use sendrook_model::ResolvedBody;
use sendrook_model::protocol_api::{
    DialectEvent, HandshakeAnswer, LiveProtocol, PREVIEW_BYTES, Row, SetupCx, Step,
    Transport as Wire, WsOut, shown,
};
use socketio::SioState;

/// Messages a tab's log keeps (the oldest go first).
pub const LOG_MAX_MESSAGES: usize = 5_000;
/// Bytes a tab's log keeps (the oldest go first).
pub const LOG_MAX_BYTES: usize = 32 * 1024 * 1024;
/// Longest body [`Engine::session_message`] returns, in bytes.
pub const MESSAGE_MAX_BYTES: usize = 2 * 1024 * 1024;
/// Wait before an SSE reconnect until the server sends `retry`, in milliseconds.
pub const SSE_DEFAULT_RETRY_MS: u64 = 3_000;
/// Waits between WebSocket reconnect attempts, in seconds; the last one repeats.
const BACKOFF_S: [u64; 6] = [1, 2, 4, 8, 16, 30];
/// How long an MQTT CONNECT waits for its CONNACK when the request sets no timeout.
const MQTT_DEFAULT_CONNACK_WAIT: Duration = Duration::from_secs(20);

type Ws = WebSocketStream<Box<dyn Io>>;
/// A command of a session handle and where its outcome goes.
pub(crate) type Cmd = (SessionCmd, oneshot::Sender<Result<(), EngineError>>);
type Chunks = mpsc::Receiver<Result<Bytes, HttpError>>;

/// Now, in microseconds since the Unix epoch: the clock of logged messages and handshakes.
pub(crate) fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

/// An open connection of a session.
enum Conn {
    Ws(Box<Ws>),
    /// The body of an event stream.
    Sse(Chunks),
    /// A raw byte stream (MQTT over TCP or TLS).
    Stream(Box<dyn Io>),
}

/// Where a dialect step writes: a WebSocket or a raw stream.
enum Link<'a> {
    Ws(&'a mut Ws),
    Stream(&'a mut Box<dyn Io>),
}

/// What a handshake opened.
struct Opened {
    conn: Conn,
    /// The protocol over a WebSocket, fresh for each connection; `None` keeps the
    /// session's registry protocol.
    dialect: Option<Dialect>,
    handshake: SessionHandshake,
    /// The session's history entry, when this send records one.
    entry: Option<history::Entry>,
    /// Rows the protocol handshake logged before the session opens (MQTT CONNECT,
    /// CONNACK).
    rows: Vec<Row>,
}

/// How a handshake that got a response ended.
enum Connected {
    Open(Box<Opened>),
    /// The server answered without opening (SSE 204 or a bad response).
    Refused(CloseBy),
}

/// What the transport handed over after the head.
enum Transport {
    Ws(Box<dyn Io>, Bytes, WsSetup),
    Sse(Chunks),
    /// MQTT after its CONNACK.
    Mqtt(Box<MqttOpened>),
    /// A registry protocol after its handshake.
    Ext(Box<StreamOpened>),
}

/// A connection past the handshake of a registry protocol.
struct StreamOpened {
    conn: Conn,
    subprotocol: Option<String>,
    /// The handshake, any retry, the answer.
    rows: Vec<Row>,
}

/// An MQTT connection past its CONNACK.
struct MqttOpened {
    conn: Conn,
    state: mqtt::MqttState,
    subprotocol: Option<String>,
    /// CONNECT, any version fallback, CONNACK.
    rows: Vec<Row>,
}

/// What an MQTT session remembers across its connections.
#[derive(Default)]
struct MqttMemory {
    /// The broker refused v5 once: every later CONNECT is 3.1.1.
    v311: AtomicBool,
    /// A connection opened: the session's history entry exists, a refused reconnect
    /// writes none.
    opened: AtomicBool,
    /// A connection was lost: the next one resumes the session.
    lost: bool,
    /// The filters subscribed to, while no connection holds them.
    subs: Vec<MqttSubscribe>,
    /// Publishes with QoS 1 or 2 not completed, by packet id, and whether their PUBREL
    /// was sent, while no connection holds them.
    unacked: Vec<(u16, MqttPublish, bool)>,
    /// The packet ids in flight, so a resent publish keeps its id.
    ids: mqtt::PacketIds,
}

/// Why an SSE response head opens no stream: 204 ends the session, anything but a 200
/// `text/event-stream` is `sse.bad_response`.
fn refusal(status: u16, headers: &[(String, String)]) -> Option<CloseBy> {
    if status == 204 {
        return Some(CloseBy::Server);
    }
    let content_type = (headers.iter())
        .find(|(n, _)| n.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.split(';').next().unwrap_or_default().trim().to_owned())
        .unwrap_or_default();
    if status == 200 && content_type.eq_ignore_ascii_case("text/event-stream") {
        return None;
    }
    let e = EngineError::SseBadResponse {
        status,
        content_type,
    };
    Some(CloseBy::Error { error: info(&e) })
}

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

/// The running session of a tab.
pub(crate) struct Live {
    pub(crate) cmds: mpsc::Sender<Cmd>,
    pub(crate) stop: CancellationToken,
    /// The request the session was opened for.
    pub(crate) request: Id,
    /// The client of an MCP session, for list and call.
    pub(crate) mcp: Option<McpLive>,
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
    pub(crate) fn claim(&self, tab: &str, live: Live) -> Result<u64, EngineError> {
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
    pub(crate) fn release(&self, tab: &str, generation: u64) {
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

    /// The command channel of session `generation` of `tab`, while it is open.
    pub(crate) fn cmds(&self, tab: &str, generation: u64) -> Option<mpsc::Sender<Cmd>> {
        let state = self.state();
        let t = state.tabs.get(tab).filter(|t| t.generation == generation)?;
        t.live.as_ref().map(|l| l.cmds.clone())
    }

    /// Logs a message of session `generation` of `tab`: its `seq` and time; `None` when
    /// the tab no longer belongs to that session (forgotten or taken over).
    pub(crate) fn log(
        &self,
        tab: &str,
        generation: u64,
        binary: bool,
        data: &Bytes,
    ) -> Option<(u64, u64)> {
        let now = unix_us();
        let mut state = self.state();
        let t = (state.tabs.get_mut(tab)).filter(|t| t.generation == generation)?;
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
        Some((t.last_seq, t.last_us))
    }

    /// The MCP client of the session open in `tab` and the request it was opened for,
    /// if it is a connected MCP session.
    pub(crate) fn mcp(&self, tab: &str) -> Option<(McpLive, Id)> {
        let state = self.state();
        let live = state.tabs.get(tab)?.live.as_ref()?;
        Some((live.mcp.clone()?, live.request))
    }

    /// Hands the connected MCP session `mcp` to session `generation` of `tab`; `false` when
    /// the tab no longer belongs to that session.
    pub(crate) fn set_mcp(&self, tab: &str, generation: u64, mcp: McpLive) -> bool {
        let mut state = self.state();
        let live = (state.tabs.get_mut(tab))
            .filter(|t| t.generation == generation)
            .and_then(|t| t.live.as_mut());
        live.map(|l| l.mcp = Some(mcp)).is_some()
    }

    /// Whether a session is open in `tab`.
    pub(crate) fn is_open(&self, tab: &str) -> bool {
        (self.state().tabs.get(tab)).is_some_and(|t| t.live.is_some())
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
    /// The handle of session `generation` of `tab`, as [`Registry::claim`] returned it.
    pub(crate) fn new(registry: Registry, tab: String, generation: u64) -> Self {
        SessionHandle {
            registry,
            tab,
            generation,
        }
    }

    /// Sends `m` on the open connection and returns once it is written;
    /// `session.receive_only` on SSE, `session.not_open` while it reconnects or after
    /// it ended.
    pub async fn send(&self, m: OutgoingMessage) -> Result<(), EngineError> {
        self.call(SessionCmd::Send(m)).await
    }

    /// Emits a Socket.IO event; `session.cmd_unsupported` on any other session.
    pub async fn emit(&self, emit: SioEmit) -> Result<(), EngineError> {
        self.call(SessionCmd::Emit(emit)).await
    }

    /// Publishes an MQTT message and returns once its packet is written;
    /// `session.cmd_unsupported` on any other session.
    pub async fn publish(&self, publish: MqttPublish) -> Result<(), EngineError> {
        self.call(SessionCmd::Publish(publish)).await
    }

    /// Subscribes to an MQTT topic filter; `session.cmd_unsupported` on any other session.
    pub async fn subscribe(&self, subscribe: MqttSubscribe) -> Result<(), EngineError> {
        self.call(SessionCmd::Subscribe(subscribe)).await
    }

    /// Unsubscribes from an MQTT topic filter; `session.cmd_unsupported` on any other
    /// session.
    pub async fn unsubscribe(&self, filter: String) -> Result<(), EngineError> {
        self.call(SessionCmd::Unsubscribe { filter }).await
    }

    /// Closes with `code` (default 1000) and `reason`; codes other than 1000 and
    /// 3000–4999 are refused.
    pub async fn close(
        &self,
        code: Option<u16>,
        reason: Option<String>,
    ) -> Result<(), EngineError> {
        if let Some(code) = code.filter(|c| *c != 1000 && !(3000..=4999).contains(c)) {
            self.cmds()?;
            return Err(EngineError::SessionCloseCodeInvalid { code });
        }
        self.call(SessionCmd::Close { code, reason }).await
    }

    /// Half-closes the request stream of a client or bidi gRPC call; once the session
    /// has ended there is no stream left to close, so it does nothing.
    pub async fn end_stream(&self) -> Result<(), EngineError> {
        match self.call(SessionCmd::EndStream).await {
            Err(EngineError::SessionNotOpen) => Ok(()),
            done => done,
        }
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

/// Writes `data` to a raw stream; `false` when the connection is lost.
async fn write_all(io: &mut Box<dyn Io>, data: &[u8]) -> bool {
    io.write_all(data).await.is_ok() && io.flush().await.is_ok()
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

/// What a dialect starts with, known before the network.
enum Setup {
    /// A protocol over the frames of a WebSocket that opens with the upgrade.
    Ws(WsSetup),
    /// MQTT, opened by its CONNACK.
    Mqtt {
        connect: Box<mqtt::Connect>,
        /// Over a WebSocket (`ws`/`wss`), else a raw stream (`mqtt`/`mqtts`).
        ws: bool,
    },
    /// A registry protocol, opened by its own handshake over `Wire`.
    Ext(Wire),
}

/// What a WebSocket dialect starts with, known before the upgrade.
enum WsSetup {
    Plain,
    GraphqlWs {
        protocol: GraphqlWsProtocol,
        init_payload: Option<String>,
        payload: String,
    },
    Socketio {
        namespace: String,
        auth: Option<String>,
        connect_wait: Duration,
    },
}

/// Points the prepared request of a dialect session at its WebSocket (URL and
/// `Sec-WebSocket-Protocol`) and checks the dialect's JSON objects, before the network.
/// `auth` is the request's effective auth; `v311` that its MQTT broker fell back; `live`
/// the session's registry protocol, which a request of `request_kind` it serves needs.
fn dialect_setup(
    p: &mut Prepared,
    kind: Kind,
    request_kind: RequestKind,
    auth: &Auth,
    v311: bool,
    live: Option<&mut (dyn LiveProtocol + '_)>,
) -> Result<Setup, EngineError> {
    let request = &mut p.request;
    let protocol = |h: &ResolvedHeader| h.name.eq_ignore_ascii_case("sec-websocket-protocol");
    match kind {
        Kind::Plain => Ok(Setup::Ws(WsSetup::Plain)),
        Kind::Ext => {
            // The request turned into a kind the session was not opened with.
            let live = live.ok_or(EngineError::SendKindUnsupported { kind: request_kind })?;
            let cx = SetupCx {
                request,
                auth,
                secrets: &mut p.secrets,
                warnings: &mut p.warnings,
            };
            live.setup(cx)
                .map(Setup::Ext)
                .map_err(EngineError::Protocol)
        }
        Kind::Mqtt => {
            // The login: Basic auth as interpolated, else the URL's userinfo. Neither
            // goes out as HTTP auth, not even in a WebSocket handshake.
            let is_auth = |h: &ResolvedHeader| h.origin.kind == HeaderOriginKind::Auth;
            let basic = match auth {
                Auth::Basic(_) => (request.headers.iter())
                    .filter(|h| is_auth(h) && h.name.eq_ignore_ascii_case("authorization"))
                    .find_map(|h| h.value.strip_prefix("Basic "))
                    .and_then(|c| STANDARD.decode(c).ok())
                    .and_then(|b| String::from_utf8(b).ok())
                    .and_then(|s| s.split_once(':').map(|(u, p)| (u.to_owned(), p.to_owned()))),
                _ => None,
            };
            if let Some((_, password)) = &basic {
                p.secrets.push(password.clone());
            }
            if !matches!(auth, Auth::Inherit | Auth::None | Auth::Basic(_)) {
                let name = serde_json::to_value(auth)
                    .ok()
                    .and_then(|v| v["type"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                p.warnings.push(
                    Diagnostic::new(
                        "mqtt.auth_unsupported",
                        "MQTT logs in with Basic auth only; this auth is not sent",
                    )
                    .arg("auth", name),
                );
            }
            let mut userinfo = None;
            if let Ok(mut url) = url::Url::parse(&request.url)
                && !url.username().is_empty()
            {
                let password = mqtt::userinfo(url.password().unwrap_or_default());
                userinfo = Some((mqtt::userinfo(url.username()), password.clone()));
                p.secrets.push(password);
                let _ = url.set_username("");
                let _ = url.set_password(None);
                request.url = url.to_string();
            }
            request.headers.retain(|h| !is_auth(h));
            request.auth = WireAuth::None;
            let spec = p.mqtt.take().unwrap_or_default();
            let connect = mqtt::Connect::new(spec, v311, basic.or(userinfo))?;
            let ws = ["ws:", "wss:"]
                .iter()
                .any(|s| (request.url.get(..s.len())).is_some_and(|u| u.eq_ignore_ascii_case(s)));
            if ws {
                request.headers.retain(|h| !protocol(h));
                request.headers.push(ResolvedHeader {
                    name: "Sec-WebSocket-Protocol".into(),
                    value: "mqtt".into(),
                    origin: HeaderOrigin::auto(),
                });
            }
            Ok(Setup::Mqtt {
                connect: Box::new(connect),
                ws,
            })
        }
        Kind::GraphqlWs => {
            let spec = p.graphql_ws.take().unwrap_or_default();
            let init_payload =
                dialect::json_object(&spec.init_payload).map_err(|(line, column)| {
                    EngineError::GraphqlInitPayloadInvalid { line, column }
                })?;
            // The GraphQL body (`query`, `variables`, `operationName`) is the operation.
            let payload = match std::mem::replace(&mut request.body, ResolvedBody::None) {
                ResolvedBody::Raw { text, .. } => text,
                _ => String::new(),
            };
            let url = match spec.url.trim() {
                "" => &request.url,
                url => url,
            };
            request.url = dialect::ws_scheme(url);
            request.headers.retain(|h| !protocol(h));
            request.headers.push(ResolvedHeader {
                name: "Sec-WebSocket-Protocol".into(),
                value: dialect::offered(spec.protocol).into(),
                origin: HeaderOrigin::auto(),
            });
            Ok(Setup::Ws(WsSetup::GraphqlWs {
                protocol: spec.protocol,
                init_payload,
                payload,
            }))
        }
        Kind::Socketio => {
            let spec = p.socketio.take().unwrap_or_default();
            let auth = dialect::json_object(&spec.auth)
                .map_err(|(line, column)| EngineError::SioAuthInvalid { line, column })?;
            let mut namespace = "/".to_owned();
            if let Some((url, ns)) = dialect::sio_url(&request.url, &spec.path) {
                request.url = url;
                namespace = ns;
            }
            // After the user's query and params.
            request.params.push(("EIO".into(), "4".into()));
            request
                .params
                .push(("transport".into(), "websocket".into()));
            request.headers.retain(|h| !protocol(h));
            Ok(Setup::Ws(WsSetup::Socketio {
                namespace,
                auth,
                connect_wait: dialect::sio_connect_wait(request.settings.timeout_ms),
            }))
        }
    }
}

/// The `Sec-WebSocket-Protocol` a handshake answer agreed to.
fn agreed(headers: &[(String, String)]) -> Option<String> {
    (headers.iter())
        .find(|(n, _)| n.eq_ignore_ascii_case("sec-websocket-protocol"))
        .map(|(_, v)| v.trim().to_owned())
}

/// The client side of an upgraded connection; `leftover` was read past the 101.
async fn ws_stream(io: Box<dyn Io>, leftover: Bytes) -> Ws {
    let config = WebSocketConfig::default()
        .max_message_size(Some(ws::MAX_MESSAGE_BYTES))
        .max_frame_size(Some(ws::MAX_FRAME_BYTES));
    WebSocketStream::from_partially_read(io, leftover.to_vec(), Role::Client, Some(config)).await
}

/// The dialect of a WebSocket that opened with `subprotocol` agreed.
fn ws_dialect(setup: WsSetup, subprotocol: Option<&str>) -> Dialect {
    match setup {
        WsSetup::Plain => Dialect::Plain,
        WsSetup::GraphqlWs {
            protocol,
            init_payload,
            payload,
        } => {
            // No subprotocol in the 101: the one asked for, graphql-transport-ws on auto.
            let legacy = match subprotocol {
                Some(agreed) => agreed == "graphql-ws",
                None => protocol == GraphqlWsProtocol::Legacy,
            };
            Dialect::GraphqlWs(GqlState::new(legacy, init_payload, payload))
        }
        WsSetup::Socketio {
            namespace,
            auth,
            connect_wait,
        } => Dialect::Socketio(Box::new(SioState::new(namespace, auth, connect_wait))),
    }
}

/// What opening a connection hands to the session.
type Up = (
    SentRequest,
    ResponseHead,
    Timing,
    Option<TlsInfo>,
    Transport,
);

/// Opens the MQTT connection of `p` through its CONNACK: a raw stream for
/// `mqtt`/`mqtts`, a WebSocket offering `mqtt` for `ws`/`wss`. A v5 CONNECT the broker
/// does not support is retried once as 3.1.1, which `memory` keeps for later connects.
/// The CONNACK wait is the request timeout (20 s when it sets none).
async fn mqtt_open(
    p: &Prepared,
    connect: &mut mqtt::Connect,
    ws: bool,
    cancel: &CancellationToken,
    memory: &MqttMemory,
) -> Result<Up, EngineError> {
    let wait = match p.request.settings.timeout_ms {
        0 => MQTT_DEFAULT_CONNACK_WAIT,
        ms => Duration::from_millis(ms),
    };
    let mut rows = Vec::new();
    loop {
        let bytes = connect.bytes()?;
        let size = bytes.len() as u64;
        let (mut sent, mut head, timing, tls, conn, answer) = if ws {
            let (sent, head, timing, tls, mut stream) = dial_ws(p, cancel).await?;
            rows.push(connect.row(bytes.len()));
            let answer = connack(Link::Ws(&mut stream), bytes, connect, wait, cancel).await;
            (sent, head, timing, tls, Conn::Ws(stream), answer)
        } else {
            let (sent, head, timing, tls, mut io) = dial_stream(p, cancel).await?;
            rows.push(connect.row(bytes.len()));
            let answer = connack(Link::Stream(&mut io), bytes, connect, wait, cancel).await;
            (sent, head, timing, tls, Conn::Stream(io), answer)
        };
        let accepted = match answer? {
            mqtt::Answer::Unsupported => {
                memory.v311.store(true, Ordering::Relaxed);
                rows.push(connect.fall_back()?);
                continue;
            }
            mqtt::Answer::Accepted(accepted) => *accepted,
        };
        rows.push(accepted.row);
        let subprotocol = match ws {
            true => agreed(&head.headers),
            false => {
                // The handshake of a raw stream is the CONNECT and its CONNACK.
                sent.body_size = size;
                head.reason = accepted.reason.to_owned();
                head.headers = accepted.properties;
                Some(connect.subprotocol().to_owned())
            }
        };
        let opened = MqttOpened {
            conn,
            state: accepted.state,
            subprotocol,
            rows,
        };
        return Ok((sent, head, timing, tls, Transport::Mqtt(Box::new(opened))));
    }
}

/// What dialing a host hands over before any protocol bytes.
type Dialed<T> = (SentRequest, ResponseHead, Timing, Option<TlsInfo>, T);

/// The WebSocket of `p`, upgraded.
async fn dial_ws(p: &Prepared, cancel: &CancellationToken) -> Result<Dialed<Box<Ws>>, EngineError> {
    let u = (sendrook_http::connect_upgrade(&p.request, &p.opts, cancel.clone()).await)
        .map_err(|e| p.hide(e))?;
    let stream = Box::new(ws_stream(u.io, u.leftover).await);
    Ok((u.sent, u.head, u.timing, u.tls_info, stream))
}

/// A raw stream to the host of `p` (TCP, or TLS for a secure scheme); its sent request
/// and head are blank until the protocol's handshake fills them.
async fn dial_stream(
    p: &Prepared,
    cancel: &CancellationToken,
) -> Result<Dialed<Box<dyn Io>>, EngineError> {
    let url = url::Url::parse(&p.request.url).map_err(|e| {
        p.hide(HttpError::InvalidUrl {
            url: p.request.url.clone(),
            reason: e.to_string(),
        })
    })?;
    let settings = &p.request.settings;
    let s = (sendrook_http::stream_connect(&url, settings, &p.opts, cancel.clone()).await)
        .map_err(|e| p.hide(e))?;
    let sent = SentRequest {
        method: "CONNECT".into(),
        url: s.origin.to_string(),
        version: HttpVersion::Http11,
        headers: Vec::new(),
        body_size: 0,
    };
    let head = ResponseHead {
        status: 0,
        reason: String::new(),
        version: HttpVersion::Http11,
        headers: Vec::new(),
    };
    Ok((sent, head, s.timing, s.tls_info, s.io))
}

/// Opens the connection of `p` for the registry protocol `live` through its
/// handshake: a raw stream or a WebSocket, as `wire` says. A `Retry` answer logs its
/// row and handshakes again on a new connection. A refusal sets `keeps_entry` when it
/// still records the session's history entry.
async fn stream_open(
    p: &Prepared,
    live: &mut (dyn LiveProtocol + '_),
    wire: Wire,
    cancel: &CancellationToken,
    keeps_entry: &mut bool,
) -> Result<Up, EngineError> {
    let mut rows = Vec::new();
    loop {
        let (bytes, row) = live.handshake().map_err(EngineError::Protocol)?;
        let size = bytes.len() as u64;
        let (mut sent, mut head, timing, tls, conn, answer) = match wire {
            Wire::WebSocket => {
                let (sent, head, timing, tls, mut stream) = dial_ws(p, cancel).await?;
                rows.push(row);
                let answer = handshake(Link::Ws(&mut stream), bytes, live, cancel).await;
                (sent, head, timing, tls, Conn::Ws(stream), answer)
            }
            Wire::Stream => {
                let (sent, head, timing, tls, mut io) = dial_stream(p, cancel).await?;
                rows.push(row);
                let answer = handshake(Link::Stream(&mut io), bytes, live, cancel).await;
                (sent, head, timing, tls, Conn::Stream(io), answer)
            }
        };
        let (sent_body, reason, headers, subprotocol) = match answer? {
            HandshakeAnswer::Accepted {
                sent_body,
                reason,
                headers,
                subprotocol,
            } => (sent_body, reason, headers, subprotocol),
            HandshakeAnswer::Retry(row) => {
                rows.push(row);
                continue;
            }
            HandshakeAnswer::Refused {
                error,
                first_keeps_entry,
            } => {
                *keeps_entry = first_keeps_entry;
                return Err(EngineError::Protocol(error));
            }
            HandshakeAnswer::Pending => unreachable!("the handshake reads past Pending"),
        };
        let subprotocol = match wire {
            Wire::WebSocket => agreed(&head.headers),
            Wire::Stream => {
                // The handshake of a raw stream is the protocol's own exchange.
                sent.body_size = sent_body.unwrap_or(size);
                head.reason = reason;
                head.headers = headers;
                subprotocol
            }
        };
        let opened = StreamOpened {
            conn,
            subprotocol,
            rows,
        };
        return Ok((sent, head, timing, tls, Transport::Ext(Box::new(opened))));
    }
}

/// Writes the handshake `bytes` of `live` and reads until it answers, within its
/// handshake wait.
async fn handshake(
    link: Link<'_>,
    bytes: Vec<u8>,
    live: &mut (dyn LiveProtocol + '_),
    cancel: &CancellationToken,
) -> Result<HandshakeAnswer, EngineError> {
    let answer = async {
        let Some(wait) = live.handshake_wait() else {
            return greet(link, bytes, live).await;
        };
        match tokio::time::timeout(wait, greet(link, bytes, &mut *live)).await {
            Ok(answer) => answer,
            Err(_) => Err(EngineError::Protocol(live.handshake_timeout_error(wait))),
        }
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(EngineError::from(HttpError::Cancelled)),
        answer = answer => answer,
    }
}

/// The handshake exchange of `live`: never `Pending`.
async fn greet(
    mut link: Link<'_>,
    bytes: Vec<u8>,
    live: &mut (dyn LiveProtocol + '_),
) -> Result<HandshakeAnswer, EngineError> {
    let lost = || {
        let aborted = std::io::Error::from(std::io::ErrorKind::ConnectionAborted);
        EngineError::from(HttpError::Io(aborted))
    };
    let written = match &mut link {
        Link::Ws(ws) => ws.send(Message::binary(bytes)).await.is_ok(),
        Link::Stream(io) => write_all(io, &bytes).await,
    };
    if !written {
        return Err(lost());
    }
    let mut buf = Vec::new();
    loop {
        match live
            .on_handshake_bytes(&mut buf)
            .map_err(EngineError::Protocol)?
        {
            HandshakeAnswer::Pending => {}
            answer => return Ok(answer),
        }
        match &mut link {
            Link::Ws(ws) => match ws.next().await {
                Some(Ok(Message::Binary(b))) => buf.extend_from_slice(&b),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => return Err(lost()),
            },
            Link::Stream(io) => {
                if !matches!(io.read_buf(&mut buf).await, Ok(n) if n > 0) {
                    return Err(lost());
                }
            }
        }
    }
}

/// Writes the CONNECT `bytes` and reads the broker's answer, within `wait`
/// (`mqtt.connack_timeout`).
async fn connack(
    link: Link<'_>,
    bytes: Vec<u8>,
    connect: &mqtt::Connect,
    wait: Duration,
    cancel: &CancellationToken,
) -> Result<mqtt::Answer, EngineError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(EngineError::from(HttpError::Cancelled)),
        answer = tokio::time::timeout(wait, exchange(link, bytes, connect)) => {
            answer.unwrap_or(Err(EngineError::MqttConnackTimeout {
                ms: wait.as_millis() as u64,
            }))
        }
    }
}

async fn exchange(
    mut link: Link<'_>,
    bytes: Vec<u8>,
    connect: &mqtt::Connect,
) -> Result<mqtt::Answer, EngineError> {
    let lost = || {
        let aborted = std::io::Error::from(std::io::ErrorKind::ConnectionAborted);
        EngineError::from(HttpError::Io(aborted))
    };
    let written = match &mut link {
        Link::Ws(ws) => ws.send(Message::binary(bytes)).await.is_ok(),
        Link::Stream(io) => write_all(io, &bytes).await,
    };
    if !written {
        return Err(lost());
    }
    let mut buf = BytesMut::new();
    loop {
        if let Some(answer) = mqtt::connack(connect, &mut buf)? {
            return Ok(answer);
        }
        match &mut link {
            Link::Ws(ws) => match ws.next().await {
                Some(Ok(Message::Binary(b))) => buf.extend_from_slice(&b),
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => return Err(lost()),
            },
            Link::Stream(io) => {
                if !matches!(io.read_buf(&mut buf).await, Ok(n) if n > 0) {
                    return Err(lost());
                }
            }
        }
    }
}

/// What a logged message carries besides its bytes.
#[derive(Default)]
struct Tags {
    /// Shown instead of the bytes.
    preview: Option<String>,
    /// The wire size when it is more than the bytes.
    size: Option<u64>,
    sse_event: Option<String>,
    sse_id: Option<String>,
    event: Option<String>,
    ack_id: Option<u64>,
    op_id: Option<String>,
    topic: Option<String>,
    qos: Option<u8>,
    retain: Option<bool>,
    packet_id: Option<u16>,
}

/// How a session's read/write loop ended.
enum End {
    Closed(Option<u16>, Option<String>, CloseBy),
    /// The connection was lost without a close frame.
    Dropped,
}

/// One live WebSocket or SSE session, driven on the engine's runtime.
struct Run {
    engine: Engine,
    tab: String,
    generation: u64,
    id: Id,
    kind: RequestKind,
    ctx: SendContext,
    events: mpsc::Sender<SessionEvent>,
    stop: CancellationToken,
    reconnect: bool,
    ping: Option<Duration>,
    /// The history entry of the first handshake: one per session, all reconnects.
    entry: Mutex<Option<history::Entry>>,
    /// SSE: the latest `retry` of the server.
    retry_ms: AtomicU64,
    /// SSE: the id sent as `Last-Event-ID` on reconnect.
    last_event_id: Mutex<Option<String>>,
    /// The protocol over the current WebSocket.
    dialect: Dialect,
    /// Reconnect attempts since the session last opened: the back-off step.
    attempts: AtomicU32,
    mqtt: MqttMemory,
}

impl Run {
    async fn emit(&self, e: SessionEvent) {
        // Full channel: wait (backpressure to the socket); a gone listener drops events.
        let _ = self.events.send(e).await;
    }

    async fn message(&self, dir: MessageDir, kind: MessageKind, binary: bool, data: Bytes) {
        self.logged(dir, kind, binary, data, Tags::default()).await;
    }

    /// Logs a message, adds it to the history entry and emits it; nothing once the tab
    /// is no longer this session's.
    async fn logged(
        &self,
        dir: MessageDir,
        kind: MessageKind,
        binary: bool,
        data: Bytes,
        tags: Tags,
    ) {
        let registry = &self.engine.live_sessions;
        let Some((seq, at_unix_us)) = registry.log(&self.tab, self.generation, binary, &data)
        else {
            return;
        };
        let preview = match tags.preview {
            Some(p) => cut(&p, PREVIEW_BYTES).to_owned(),
            None => shown(binary, &data, PREVIEW_BYTES).0,
        };
        let m = SessionMessage {
            seq,
            dir,
            at_unix_us,
            kind,
            preview,
            size: tags.size.unwrap_or(data.len() as u64),
            sse_event: tags.sse_event,
            sse_id: tags.sse_id,
            rpc: None,
            event: tags.event,
            ack_id: tags.ack_id,
            op_id: tags.op_id,
            topic: tags.topic,
            qos: tags.qos,
            retain: tags.retain,
            packet_id: tags.packet_id,
        };
        if let Some(entry) = self
            .entry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            entry.push(&m, binary, &data);
        }
        self.emit(SessionEvent::Message(m)).await;
    }

    /// Why a send is refused while the session cannot take it.
    fn refused(&self) -> EngineError {
        if self.kind.capabilities().receive_only {
            EngineError::SessionReceiveOnly
        } else if !self.dialect.is_plain() {
            EngineError::SessionCmdUnsupported { cmd: "send" }
        } else {
            EngineError::SessionNotOpen
        }
    }

    /// Why an emit is refused while the session reconnects.
    fn emit_refused(&self) -> EngineError {
        match self.dialect {
            Dialect::Socketio(_) => EngineError::SessionNotOpen,
            _ => EngineError::SessionCmdUnsupported { cmd: "emit" },
        }
    }

    /// Why a publish/subscribe/unsubscribe `cmd` is refused while the session
    /// reconnects.
    fn reconnecting_refused(&self, cmd: &'static str) -> EngineError {
        match self.dialect.refused_while_reconnecting() {
            true => EngineError::SessionNotOpen,
            false => EngineError::SessionCmdUnsupported { cmd },
        }
    }

    /// Writes the step a dialect made of a command and answers it; `Some` when the
    /// session ends.
    async fn answer(
        &self,
        link: Link<'_>,
        stepped: Result<Step, EngineError>,
        reply: oneshot::Sender<Result<(), EngineError>>,
        pending: &mut Option<SessionHandshake>,
    ) -> Option<End> {
        match stepped {
            Err(e) => {
                let _ = reply.send(Err(e));
                None
            }
            Ok(step) => {
                let end = self.step(link, step, pending).await;
                // A write that failed sent nothing.
                let _ = reply.send(match end {
                    Some(End::Dropped) => Err(EngineError::SessionNotOpen),
                    _ => Ok(()),
                });
                end
            }
        }
    }

    /// Writes what a dialect step says, logs its rows and handles its event; `Some` when
    /// the session ends. `pending` is the handshake `Open` waits with.
    async fn step(
        &self,
        mut link: Link<'_>,
        step: Step,
        pending: &mut Option<SessionHandshake>,
    ) -> Option<End> {
        let mut closed = None;
        for out in step.out {
            let written = match (&mut link, out) {
                (Link::Ws(ws), WsOut::Text(text)) => ws.send(Message::text(text)).await.is_ok(),
                (Link::Ws(ws), WsOut::Binary(data)) => ws.send(Message::binary(data)).await.is_ok(),
                (Link::Ws(ws), WsOut::Close(code, reason)) => {
                    closed = Some((code, reason.clone()));
                    let close = CloseFrame {
                        code: CloseCode::from(code),
                        reason: reason.into(),
                    };
                    (**ws).close(Some(close)).await.is_ok()
                }
                (Link::Stream(io), WsOut::Text(text)) => write_all(io, text.as_bytes()).await,
                (Link::Stream(io), WsOut::Binary(data)) => write_all(io, &data).await,
                (Link::Stream(io), WsOut::Close(code, reason)) => {
                    closed = Some((code, reason));
                    io.shutdown().await.is_ok()
                }
            };
            if !written && closed.is_none() {
                return Some(End::Dropped);
            }
        }
        // `Open` first, then the rows of the step that opened (as a plain WebSocket does).
        if matches!(step.event, Some(DialectEvent::Open { .. })) {
            self.attempts.store(0, Ordering::Relaxed);
            if let Some(handshake) = pending.take() {
                let subprotocol = handshake.subprotocol.clone().unwrap_or_default();
                let graphql = matches!(self.dialect, Dialect::GraphqlWs(_));
                self.emit(SessionEvent::Open { handshake }).await;
                if graphql {
                    let data = Bytes::from(subprotocol);
                    (self.message(MessageDir::Info, MessageKind::Open, false, data)).await;
                }
            }
        }
        self.rows(step.rows).await;
        match step.event? {
            DialectEvent::Open { .. } => None,
            DialectEvent::End {
                reconnect: true, ..
            } if self.reconnect => Some(End::Dropped),
            DialectEvent::End { by, .. } => {
                let (code, reason) = closed.unzip();
                Some(End::Closed(code, reason.filter(|r| !r.is_empty()), by))
            }
        }
    }

    /// Logs the rows of a dialect.
    async fn rows(&self, rows: Vec<Row>) {
        for row in rows {
            let tags = Tags {
                preview: Some(row.preview),
                size: Some(row.size),
                event: row.event,
                ack_id: row.ack_id,
                op_id: row.op_id,
                topic: row.topic,
                qos: row.qos,
                retain: row.retain,
                packet_id: row.packet_id,
                ..Tags::default()
            };
            let data = match row.binary {
                true => Bytes::from(STANDARD.decode(&row.raw).unwrap_or_default()),
                false => Bytes::from(row.raw),
            };
            (self.logged(row.dir, row.kind, row.binary, data, tags)).await;
        }
    }

    /// The answer to `EndStream`: WebSocket and SSE sessions have no request stream.
    fn no_stream(&self) -> EngineError {
        EngineError::SendKindUnsupported { kind: self.kind }
    }

    async fn note(&self, kind: MessageKind) {
        self.message(MessageDir::Info, kind, false, Bytes::new())
            .await;
    }

    async fn drive(mut self, first: Connected, mut cmds: mpsc::Receiver<Cmd>) {
        let mut next = first;
        let (code, reason, by) = loop {
            let opened = match next {
                Connected::Open(opened) => *opened,
                Connected::Refused(by) => break (None, None, by),
            };
            {
                let mut entry = self.entry.lock().unwrap_or_else(PoisonError::into_inner);
                if entry.is_none() {
                    *entry = opened.entry;
                }
            }
            let handshake = opened.handshake;
            if let Some(dialect) = opened.dialect {
                self.dialect = dialect;
            }
            if let Dialect::Mqtt(m) = &mut self.dialect {
                m.resume(&mut self.mqtt);
            }
            self.rows(opened.rows).await;
            // A dialect opens once its own handshake completes.
            let mut pending = None;
            if self.dialect.is_plain() {
                self.attempts.store(0, Ordering::Relaxed);
                // The open row reads the subprotocol the server agreed to (empty when none).
                let subprotocol = Bytes::from(handshake.subprotocol.clone().unwrap_or_default());
                self.emit(SessionEvent::Open { handshake }).await;
                self.message(MessageDir::Info, MessageKind::Open, false, subprotocol)
                    .await;
            } else {
                pending = Some(handshake);
            }
            let end = match opened.conn {
                Conn::Ws(mut ws) => self.pump(&mut ws, &mut cmds, &mut pending).await,
                Conn::Sse(mut chunks) => self.pump_sse(&mut chunks, &mut cmds).await,
                Conn::Stream(mut io) => self.pump_stream(&mut io, &mut cmds, &mut pending).await,
            };
            if matches!(end, End::Dropped) {
                let lost = self.dialect.on_lost();
                self.rows(lost).await;
                if let Dialect::Mqtt(m) = &mut self.dialect {
                    m.keep(&mut self.mqtt);
                }
            }
            match end {
                End::Closed(code, reason, by) => break (code, reason, by),
                End::Dropped if self.reconnect => match self.redial(&mut cmds).await {
                    Ok(connected) => next = connected,
                    Err(end) => break end,
                },
                End::Dropped if self.dialect.is_plain() => break (None, None, CloseBy::Server),
                End::Dropped => {
                    let lost = std::io::Error::from(std::io::ErrorKind::ConnectionAborted);
                    let e = EngineError::from(HttpError::Io(lost));
                    break (None, None, CloseBy::Error { error: info(&e) });
                }
            }
        };
        // Logged while the tab is still this session's, so it gets the next `seq`.
        self.note(MessageKind::Close).await;
        self.engine
            .live_sessions
            .release(&self.tab, self.generation);
        let entry = self
            .entry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(entry) = entry {
            entry.record(&self.engine.handle);
        }
        self.emit(SessionEvent::Closed { code, reason, by }).await;
    }

    /// Reconnects after a lost connection until it gets a response, the user
    /// disconnects or the session is cancelled. WebSocket backs off 1, 2, 4 … 30 s, from
    /// 1 s again only once the session opened; SSE waits the latest `retry` of the server.
    async fn redial(
        &mut self,
        cmds: &mut mpsc::Receiver<Cmd>,
    ) -> Result<Connected, (Option<u16>, Option<String>, CloseBy)> {
        loop {
            let attempt = self.attempts.fetch_add(1, Ordering::Relaxed) + 1;
            let delay_ms = if self.kind.capabilities().server_retry {
                self.retry_ms.load(Ordering::Relaxed)
            } else {
                1000 * BACKOFF_S[(attempt as usize - 1).min(BACKOFF_S.len() - 1)]
            };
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
                            let _ = reply.send(Err(self.refused()));
                        }
                        Some((SessionCmd::EndStream, reply)) => {
                            let _ = reply.send(Err(self.no_stream()));
                        }
                        Some((SessionCmd::Emit(_), reply)) => {
                            let _ = reply.send(Err(self.emit_refused()));
                        }
                        Some((SessionCmd::Publish(_), reply)) => {
                            let _ = reply.send(Err(self.reconnecting_refused("publish")));
                        }
                        Some((SessionCmd::Subscribe(_), reply)) => {
                            let _ = reply.send(Err(self.reconnecting_refused("subscribe")));
                        }
                        Some((SessionCmd::Unsubscribe { .. }, reply)) => {
                            let _ = reply.send(Err(self.reconnecting_refused("unsubscribe")));
                        }
                        None => return Err((None, None, CloseBy::Cancelled)),
                    },
                    () = &mut wait => break,
                }
            }
            let last_event_id = self.last_event_id().clone();
            let opened = Box::pin(self.engine.connect(
                &self.tab,
                self.id,
                &self.ctx,
                &self.stop,
                last_event_id.as_deref(),
                &self.mqtt,
                &mut self.dialect,
            ));
            match opened.await {
                Ok(connected) => return Ok(connected),
                Err(_) if self.stop.is_cancelled() => {
                    return Err((None, None, CloseBy::Cancelled));
                }
                Err(_) => {}
            }
        }
    }

    /// Reads and writes until the session closes or the connection is lost; a dialect
    /// gets every frame, command and due tick, and `pending` is the handshake its `Open`
    /// carries.
    async fn pump(
        &mut self,
        ws: &mut Ws,
        cmds: &mut mpsc::Receiver<Cmd>,
        pending: &mut Option<SessionHandshake>,
    ) -> End {
        let mut pings =
            (self.ping).map(|p| tokio::time::interval_at(tokio::time::Instant::now() + p, p));
        let start = self.dialect.start(Instant::now());
        if let Some(end) = self.step(Link::Ws(ws), start, pending).await {
            return end;
        }
        loop {
            let tick = async {
                match &mut pings {
                    Some(p) => {
                        p.tick().await;
                    }
                    None => std::future::pending().await,
                }
            };
            let deadline = self.dialect.deadline();
            let due = async {
                match deadline {
                    Some(at) => tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return End::Closed(None, None, CloseBy::Cancelled),
                cmd = cmds.recv() => match cmd {
                    None => return End::Closed(None, None, CloseBy::Cancelled),
                    Some((SessionCmd::Send(_), reply)) if !self.dialect.is_plain() => {
                        let _ = reply.send(Err(self.refused()));
                    }
                    Some((SessionCmd::Close { code, reason }, reply)) if !self.dialect.is_plain() => {
                        let goodbye = self.dialect.on_close();
                        let said = goodbye.out.iter().any(|o| matches!(o, WsOut::Close(..)));
                        let goodbye = Step { event: None, ..goodbye };
                        let _ = self.step(Link::Ws(ws), goodbye, pending).await;
                        let code = code.unwrap_or(1000);
                        if !said {
                            let close = CloseFrame {
                                code: CloseCode::from(code),
                                reason: reason.clone().unwrap_or_default().into(),
                            };
                            let _ = ws.close(Some(close)).await;
                        }
                        let _ = reply.send(Ok(()));
                        let drain = async { while let Some(Ok(_)) = ws.next().await {} };
                        let _ = tokio::time::timeout(Duration::from_secs(1), drain).await;
                        return End::Closed(Some(code), reason, CloseBy::Client);
                    }
                    Some((
                        cmd @ (SessionCmd::Emit(_)
                        | SessionCmd::Publish(_)
                        | SessionCmd::Subscribe(_)
                        | SessionCmd::Unsubscribe { .. }),
                        reply,
                    )) => {
                        let stepped = self.dialect.on_cmd(&cmd, Instant::now());
                        if let Some(end) = self.answer(Link::Ws(ws), stepped, reply, pending).await {
                            return end;
                        }
                    }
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
                        let close = CloseFrame {
                            code: CloseCode::from(code),
                            reason: text.into(),
                        };
                        let _ = ws.close(Some(close)).await;
                        let _ = reply.send(Ok(()));
                        // The server's close reply, briefly.
                        let drain = async { while let Some(Ok(_)) = ws.next().await {} };
                        let _ = tokio::time::timeout(Duration::from_secs(1), drain).await;
                        return End::Closed(Some(code), reason, CloseBy::Client);
                    }
                    Some((SessionCmd::EndStream, reply)) => {
                        let _ = reply.send(Err(self.no_stream()));
                    }
                },
                () = due => {
                    let step = self.dialect.on_tick(Instant::now());
                    if let Some(end) = self.step(Link::Ws(ws), step, pending).await {
                        return end;
                    }
                }
                () = tick => {
                    if ws.send(Message::Ping(Bytes::new())).await.is_err() {
                        return End::Dropped;
                    }
                    self.message(MessageDir::Sent, MessageKind::Ping, true, Bytes::new()).await;
                }
                read = ws.next() => match read {
                    Some(Ok(Message::Text(t))) if !self.dialect.is_plain() => {
                        let step = self.dialect.on_text(t.as_str(), Instant::now());
                        if let Some(end) = self.step(Link::Ws(ws), step, pending).await {
                            return end;
                        }
                    }
                    Some(Ok(Message::Binary(b))) if !self.dialect.is_plain() => {
                        let step = self.dialect.on_binary(&b, Instant::now());
                        if let Some(end) = self.step(Link::Ws(ws), step, pending).await {
                            return end;
                        }
                    }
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
                        // A Socket.IO or MQTT server that closes the transport (a restart)
                        // is a lost connection; only its `41` or DISCONNECT closes the
                        // session.
                        if matches!(
                            self.dialect,
                            Dialect::Socketio(_) | Dialect::Mqtt(_) | Dialect::Ext(_)
                        )
                            && self.reconnect
                        {
                            return End::Dropped;
                        }
                        let by = match self.dialect.server_close(code, &reason) {
                            Some(e) => CloseBy::Error { error: info(&e) },
                            None => CloseBy::Server,
                        };
                        let reason = Some(reason).filter(|r| !r.is_empty());
                        return End::Closed(code, reason, by);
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

    /// Reads an event stream until the session closes or the stream ends.
    async fn pump_sse(&self, chunks: &mut Chunks, cmds: &mut mpsc::Receiver<Cmd>) -> End {
        let mut parser = Parser::resuming(self.last_event_id().clone());
        loop {
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return End::Closed(None, None, CloseBy::Cancelled),
                cmd = cmds.recv() => match cmd {
                    None => return End::Closed(None, None, CloseBy::Cancelled),
                    Some((SessionCmd::Send(_), reply)) => {
                        let _ = reply.send(Err(EngineError::SessionReceiveOnly));
                    }
                    Some((SessionCmd::Close { .. }, reply)) => {
                        let _ = reply.send(Ok(()));
                        return End::Closed(None, None, CloseBy::Client);
                    }
                    Some((SessionCmd::EndStream, reply)) => {
                        let _ = reply.send(Err(self.no_stream()));
                    }
                    Some((SessionCmd::Emit(_), reply)) => {
                        let _ = reply.send(Err(EngineError::SessionCmdUnsupported { cmd: "emit" }));
                    }
                    Some((SessionCmd::Publish(_), reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "publish" };
                        let _ = reply.send(Err(e));
                    }
                    Some((SessionCmd::Subscribe(_), reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "subscribe" };
                        let _ = reply.send(Err(e));
                    }
                    Some((SessionCmd::Unsubscribe { .. }, reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "unsubscribe" };
                        let _ = reply.send(Err(e));
                    }
                },
                chunk = chunks.recv() => match chunk {
                    Some(Ok(bytes)) => {
                        for item in parser.push(&bytes) {
                            if let SseEvent::TooLarge(bytes) = item {
                                let e = EngineError::SseEventTooLarge {
                                    bytes,
                                    max: MAX_EVENT_BYTES as u64,
                                };
                                return End::Closed(None, None, CloseBy::Error { error: info(&e) });
                            }
                            self.sse_item(item).await;
                        }
                        // An empty `id` clears it: the reconnect then sends none.
                        *self.last_event_id() = parser.last_event_id().map(str::to_owned);
                    }
                    Some(Err(_)) | None => return End::Dropped,
                },
            }
        }
    }

    /// Reads and writes a raw stream until the session closes or the connection is
    /// lost; the dialect gets every read, command and due tick.
    async fn pump_stream(
        &mut self,
        io: &mut Box<dyn Io>,
        cmds: &mut mpsc::Receiver<Cmd>,
        pending: &mut Option<SessionHandshake>,
    ) -> End {
        let start = self.dialect.start(Instant::now());
        if let Some(end) = self.step(Link::Stream(io), start, pending).await {
            return end;
        }
        let mut chunk = vec![0; 64 * 1024];
        loop {
            let deadline = self.dialect.deadline();
            let due = async {
                match deadline {
                    Some(at) => tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                () = self.stop.cancelled() => return End::Closed(None, None, CloseBy::Cancelled),
                cmd = cmds.recv() => {
                    let (cmd, reply) = match cmd {
                        None => return End::Closed(None, None, CloseBy::Cancelled),
                        Some(cmd) => cmd,
                    };
                    let now = Instant::now();
                    let stepped = match cmd {
                        SessionCmd::Close { .. } => {
                            let goodbye = self.dialect.on_close();
                            let goodbye = Step { event: None, ..goodbye };
                            let _ = self.step(Link::Stream(io), goodbye, pending).await;
                            let _ = io.shutdown().await;
                            let _ = reply.send(Ok(()));
                            return End::Closed(None, None, CloseBy::Client);
                        }
                        SessionCmd::Send(_) => Err(self.refused()),
                        SessionCmd::EndStream => Err(self.no_stream()),
                        cmd => self.dialect.on_cmd(&cmd, now),
                    };
                    if let Some(end) = self.answer(Link::Stream(io), stepped, reply, pending).await {
                        return end;
                    }
                }
                () = due => {
                    let step = self.dialect.on_tick(Instant::now());
                    if let Some(end) = self.step(Link::Stream(io), step, pending).await {
                        return end;
                    }
                }
                read = io.read(&mut chunk) => match read {
                    Ok(0) | Err(_) => return End::Dropped,
                    Ok(n) => {
                        let step = self.dialect.on_bytes(&chunk[..n], Instant::now());
                        if let Some(end) = self.step(Link::Stream(io), step, pending).await {
                            return end;
                        }
                    }
                },
            }
        }
    }

    async fn sse_item(&self, item: SseEvent) {
        let received = MessageDir::Received;
        match item {
            SseEvent::Event { event, data, id } => {
                let data = Bytes::from(data);
                let tags = Tags {
                    sse_event: Some(event),
                    sse_id: id,
                    ..Tags::default()
                };
                (self.logged(received, MessageKind::Event, false, data, tags)).await;
            }
            SseEvent::Comment(text) => {
                let data = Bytes::from(text);
                self.message(received, MessageKind::Comment, false, data)
                    .await;
            }
            SseEvent::Retry(ms) => self.retry_ms.store(ms, Ordering::Relaxed),
            SseEvent::TooLarge(_) => {}
        }
    }

    fn last_event_id(&self) -> MutexGuard<'_, Option<String>> {
        self.last_event_id
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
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
        let kind = request.kind;
        let protocols = &self.shared.options.protocols;
        let ext = protocols.get(kind).cloned();
        match kind {
            // A registry protocol serves its kind, once it accepts the request.
            _ if ext.is_some() => {
                Kind::of(&request, protocols)?;
            }
            RequestKind::Websocket | RequestKind::Sse => {}
            // Checked before the network: a subscription, a named operation that exists.
            RequestKind::Graphql | RequestKind::Socketio | RequestKind::Mqtt => {
                Kind::of(&request, protocols)?;
            }
            RequestKind::Grpc => {
                return crate::grpc::open(self, tab_id, id, ctx, events, cancel).await;
            }
            RequestKind::Mcp => {
                return crate::mcp::open(self, tab_id, id, ctx, events, cancel).await;
            }
            // SOAP is sent like HTTP.
            RequestKind::Http | RequestKind::Soap => {
                return Err(EngineError::SendKindUnsupported { kind });
            }
        }
        // A registry protocol decides whether it reconnects, and lives as long as the
        // session, across its connections.
        let (ext_reconnect, mut dialect) = match ext {
            Some(p) => (
                Some(p.reconnect(&request)),
                Dialect::ext(p.session(&request)),
            ),
            None => (None, Dialect::Plain),
        };
        let realtime = request.realtime.unwrap_or_default();
        // Socket.IO reconnects unless turned off; a subscription never does.
        let reconnect = match ext_reconnect {
            Some(reconnect) => reconnect,
            None => match kind {
                RequestKind::Socketio => (request.socketio.as_ref())
                    .and_then(|s| s.reconnect)
                    .unwrap_or(true),
                RequestKind::Mqtt => (request.mqtt.as_ref())
                    .and_then(|s| s.reconnect)
                    .unwrap_or(true),
                RequestKind::Graphql => false,
                _ => (realtime.reconnect).unwrap_or(kind.capabilities().reconnect_default),
            },
        };
        let stop = cancel.child_token();
        let (cmds, inbox) = mpsc::channel(16);
        let live = Live {
            cmds,
            stop: stop.clone(),
            request: id,
            mcp: None,
        };
        let generation = self.live_sessions.claim(tab_id, live)?;
        let engine = self.share();
        let tab = tab_id.to_owned();
        let opening = self.handle.spawn(async move {
            let mqtt = MqttMemory::default();
            let opened = Box::pin(engine.connect(&tab, id, &ctx, &stop, None, &mqtt, &mut dialect));
            let opened = opened.await;
            (engine, tab, ctx, stop, mqtt, dialect, opened)
        });
        let (engine, tab, ctx, stop, mqtt, dialect, opened) = match opening.await {
            Ok(done) => done,
            Err(e) => {
                self.live_sessions.release(tab_id, generation);
                return Err(EngineError::Internal(e.to_string()));
            }
        };
        let connected = match opened {
            Ok(connected) => connected,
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
            kind,
            ctx,
            events,
            stop,
            reconnect,
            ping: (realtime.ping_interval_s)
                .filter(|s| *s > 0 && kind.capabilities().ws_ping)
                .map(|s| Duration::from_secs(s.into())),
            entry: Mutex::new(None),
            retry_ms: AtomicU64::new(SSE_DEFAULT_RETRY_MS),
            last_event_id: Mutex::new(None),
            dialect,
            attempts: AtomicU32::new(0),
            mqtt,
        };
        self.handle.spawn(run.drive(connected, inbox));
        Ok(SessionHandle::new(
            self.live_sessions.clone(),
            tab,
            generation,
        ))
    }

    /// One handshake of `id`: the send pipeline up to the transport, then the WebSocket
    /// upgrade or the SSE stream head (one console entry, finished when it opens or
    /// fails); `last_event_id` goes out as `Last-Event-ID` (SSE). MQTT connects through
    /// its CONNACK, falling back to 3.1.1 once (remembered in `mqtt`); a registry
    /// protocol (held by the session's `held` dialect) through its own handshake.
    #[allow(clippy::too_many_arguments)]
    async fn connect(
        &self,
        tab: &str,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
        last_event_id: Option<&str>,
        mqtt: &MqttMemory,
        held: &mut Dialect,
    ) -> Result<Connected, EngineError> {
        let files = self.send_files().await?;
        let (plan, gate, assertions, kind, dialect, auth) = {
            let s = self.session().await?;
            let plan = chain::plan(&s, id, ctx, &files)?;
            if !plan.prompts.is_empty() {
                return Err(EngineError::PromptRequired(plan.prompts));
            }
            let request = current(&s, id)?.request;
            let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
            let blocks = Blocks::of(&anc, &request).count();
            let gate = self.gate(&s, blocks, ctx.untrusted_scripts)?;
            let dialect = Kind::of(&request, &self.shared.options.protocols)?;
            let auth = crate::auth::effective_auth(&anc, &request).0;
            (
                plan,
                gate,
                !request.assertions.is_empty(),
                request.kind,
                dialect,
                auth,
            )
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
        let mut p = match prepared {
            Prepare::Ready(p) => *p,
            Prepare::Cancelled(_) => return Err(EngineError::from(HttpError::Cancelled)),
        };
        if let Some(value) = last_event_id {
            p.request.headers.push(ResolvedHeader {
                name: "Last-Event-ID".into(),
                value: value.to_owned(),
                origin: HeaderOrigin::auto(),
            });
        }
        let console = &self.shared.console;
        let prepared_warnings = p.warnings.len();
        let v311 = mqtt.v311.load(Ordering::Relaxed);
        let mut live = held.live_mut();
        let setup = match dialect_setup(&mut p, dialect, kind, &auth, v311, live.as_deref_mut()) {
            Ok(setup) => setup,
            Err(e) => {
                console.finish(p.rec, Finish::Failed(&e));
                return Err(e);
            }
        };
        for d in &p.warnings[prepared_warnings..] {
            console.warn(p.rec.id(), d.clone());
        }
        let mut warnings = p.warnings.clone();
        if p.has_post_scripts() || assertions {
            let skipped = Diagnostic::new(
                "session.post_skipped",
                "post-response scripts and assertions do not run on a live session",
            );
            console.warn(p.rec.id(), skipped.clone());
            warnings.push(skipped);
        }
        // A refusal of a registry protocol that still records the history entry.
        let mut keeps_entry = false;
        let transport = match (setup, live) {
            (Setup::Ext(wire), Some(live)) => {
                Box::pin(stream_open(&p, live, wire, cancel, &mut keeps_entry)).await
            }
            // `dialect_setup` refuses a registry kind without the session's protocol.
            (Setup::Ext(_), None) => Err(EngineError::SendKindUnsupported { kind }),
            (Setup::Mqtt { mut connect, ws }, _) => {
                Box::pin(mqtt_open(&p, &mut connect, ws, cancel, mqtt)).await
            }
            (Setup::Ws(setup), _) => {
                let sio = matches!(setup, WsSetup::Socketio { .. });
                let up = match kind {
                    RequestKind::Sse => {
                        (sendrook_http::send_streaming(&p.request, &p.opts, cancel.clone()).await)
                            .map(|s| (s.sent, s.head, s.timing, None, Transport::Sse(s.chunks)))
                    }
                    _ => (sendrook_http::connect_upgrade(&p.request, &p.opts, cancel.clone())
                        .await)
                        .map(|u| {
                            let io = Transport::Ws(u.io, u.leftover, setup);
                            (u.sent, u.head, u.timing, u.tls_info, io)
                        }),
                };
                up.map_err(|e| match (sio, e) {
                    (true, HttpError::WsHandshake { status }) => {
                        EngineError::SioHandshakeFailed { status }
                    }
                    (_, e) => p.hide(e),
                })
            }
        };
        cookies::after_send(self, p.jar.as_ref()).await;
        let (sent, head, timing, tls, transport) = match transport {
            Ok(up) => up,
            Err(e) => {
                // A broker refusing the session's first CONNECT still leaves its entry.
                let refused = keeps_entry
                    || (matches!(e, EngineError::MqttConnectRefused { .. })
                        && !mqtt.opened.load(Ordering::Relaxed));
                let ended = match refused {
                    true => (p.take_sending()).map(|s| (s, Seen::of(&p.rec))),
                    false => None,
                };
                let cancelled = matches!(e, EngineError::Http(HttpError::Cancelled));
                match cancelled {
                    true => console.finish(p.rec, Finish::Cancelled),
                    false => console.finish(p.rec, Finish::Failed(&e)),
                }
                if let Some((sending, seen)) = ended {
                    let error_code = e.code().to_owned();
                    sending.record(&self.handle, seen, warnings, Ended::Failed { error_code });
                }
                return Err(e);
            }
        };
        let response = Response {
            status: head.status,
            reason: head.reason.clone(),
            version: head.version,
            url: sent.url.clone(),
            headers: head.headers.clone(),
            body: ResponseBody::Memory(Vec::new()),
            encoding: None,
            size: Size::default(),
            timing: timing.clone(),
            redirects: Vec::new(),
            tls: tls.clone(),
            wire_body: None,
        };
        let finish = Finish::Completed {
            sent: &sent,
            response: &response,
            prefix: &[],
        };
        let sending = p.take_sending();
        let seen = Seen::of(&p.rec);
        let keep = (sending.as_ref()).map_or(0, |s| s.body_bytes(p.rec.secrets()));
        console.finish(p.rec, finish);
        let mut subprotocol = agreed(&head.headers);
        let (conn, dialect, rows) = match transport {
            Transport::Sse(chunks) => {
                if let Some(by) = refusal(head.status, &head.headers) {
                    return Ok(Connected::Refused(by));
                }
                (Conn::Sse(chunks), Some(Dialect::Plain), Vec::new())
            }
            Transport::Ws(io, leftover, setup) => {
                let stream = ws_stream(io, leftover).await;
                let dialect = ws_dialect(setup, subprotocol.as_deref());
                (Conn::Ws(Box::new(stream)), Some(dialect), Vec::new())
            }
            Transport::Ext(opened) => {
                let StreamOpened {
                    conn,
                    subprotocol: agreed,
                    rows,
                } = *opened;
                subprotocol = agreed;
                (conn, None, rows)
            }
            Transport::Mqtt(opened) => {
                let MqttOpened {
                    conn,
                    state,
                    subprotocol: agreed,
                    rows,
                } = *opened;
                subprotocol = agreed;
                mqtt.opened.store(true, Ordering::Relaxed);
                (conn, Some(Dialect::Mqtt(Box::new(state))), rows)
            }
        };
        let entry = sending.map(|sending| {
            let head = history::Head {
                sent: sent.clone(),
                status: head.status,
                reason: head.reason.clone(),
                version: head.version,
                headers: head.headers.clone(),
                timing: timing.clone(),
                warnings: warnings.clone(),
            };
            let mut entry = history::Entry::new(sending, seen, keep, head);
            // The secret values of the request, `init_payload` and `auth` included,
            // masked from the first line on.
            entry.learn(&p.secrets);
            entry
        });
        let handshake = SessionHandshake {
            sent,
            status: head.status,
            reason: head.reason,
            headers: head.headers,
            timing,
            tls,
            subprotocol,
            warnings,
            at_unix_us: unix_us(),
        };
        Ok(Connected::Open(Box::new(Opened {
            conn,
            dialect,
            handshake,
            entry,
            rows,
        })))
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
