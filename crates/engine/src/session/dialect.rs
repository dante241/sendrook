//! The seam between a live WebSocket and the protocol spoken over it: a dialect
//! turns frames and emits into frames to write, log rows and session events.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sendrook_model::protocol_api::{LiveProtocol, ProtocolRegistry, Row, Step};
use sendrook_model::{Body, GraphqlWsProtocol, Request, RequestKind, SessionCmd};
use tokio_util::bytes::Bytes;

use super::graphql_ws::GqlState;
use super::mqtt::MqttState;
use super::socketio::SioState;
use crate::EngineError;
use crate::graphql::{OperationType, operation_type};

/// How long Socket.IO waits for the open packet and the CONNECT answer when the request
/// sets no timeout.
const SIO_DEFAULT_CONNECT_WAIT: Duration = Duration::from_secs(20);
/// The longest server-sent text an error carries, in characters.
const ERROR_TEXT_CHARS: usize = 1024;

/// The dialect a request's session speaks, before it connects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Socketio,
    GraphqlWs,
    Mqtt,
    /// Spoken by the protocol `protocols` holds for the request's kind.
    Ext,
}

impl Kind {
    /// The dialect of `request`: the protocol of its kind in `protocols` (once it
    /// accepts the request), else a built-in one; a GraphQL request opens a session
    /// only for a subscription (`send.kind_unsupported` otherwise).
    pub(crate) fn of(request: &Request, protocols: &ProtocolRegistry) -> Result<Kind, EngineError> {
        if let Some(protocol) = protocols.get(request.kind) {
            protocol.validate(request).map_err(EngineError::Protocol)?;
            return Ok(Kind::Ext);
        }
        match request.kind {
            RequestKind::Socketio => Ok(Kind::Socketio),
            RequestKind::Mqtt => Ok(Kind::Mqtt),
            RequestKind::Graphql => {
                let unsupported = EngineError::SendKindUnsupported {
                    kind: RequestKind::Graphql,
                };
                let Body::Graphql {
                    query,
                    operation_name,
                    ..
                } = &request.body
                else {
                    return Err(unsupported);
                };
                match operation_type(query, operation_name.as_deref())? {
                    OperationType::Subscription => Ok(Kind::GraphqlWs),
                    _ => Err(unsupported),
                }
            }
            _ => Ok(Kind::Plain),
        }
    }
}

/// The `Sec-WebSocket-Protocol` offer of a graphql-ws session.
pub(crate) fn offered(protocol: GraphqlWsProtocol) -> &'static str {
    match protocol {
        GraphqlWsProtocol::Auto => "graphql-transport-ws, graphql-ws",
        GraphqlWsProtocol::TransportWs => "graphql-transport-ws",
        GraphqlWsProtocol::Legacy => "graphql-ws",
    }
}

/// `url` with `http` as `ws` and `https` as `wss`; other schemes unchanged.
pub(crate) fn ws_scheme(url: &str) -> String {
    for (from, to) in [("https:", "wss:"), ("http:", "ws:")] {
        if url
            .get(..from.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(from))
        {
            return format!("{to}{}", &url[from.len()..]);
        }
    }
    url.to_owned()
}

/// A Socket.IO URL: the path of `url` as the namespace (`/` when empty), replaced by
/// `path` (`/socket.io/` when empty); the query stays. `None` when `url` does not parse
/// (the transport then reports it).
pub(crate) fn sio_url(url: &str, path: &str) -> Option<(String, String)> {
    let mut parsed = url::Url::parse(url).ok()?;
    let namespace = match parsed.path() {
        "" => "/".to_owned(),
        p => p.to_owned(),
    };
    parsed.set_path(match path {
        "" => "/socket.io/",
        p => p,
    });
    Some((ws_scheme(parsed.as_str()), namespace))
}

/// `None` for blank `text`, else `text` as compact JSON when it is a JSON object (keys
/// in their order); otherwise where it fails: the parse error, or the first character
/// of a value that is not an object.
pub(crate) fn json_object(text: &str) -> Result<Option<String>, (usize, usize)> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(object @ serde_json::Value::Object(_)) => Ok(Some(object.to_string())),
        Ok(_) => {
            let before = &text[..text.len() - text.trim_start().len()];
            let line = before.matches('\n').count() + 1;
            let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
            Err((line, column))
        }
        Err(e) => Err((e.line(), e.column())),
    }
}

/// The Socket.IO connect wait: the request timeout, or 20 s when it sets none.
pub(crate) fn sio_connect_wait(timeout_ms: u64) -> Duration {
    match timeout_ms {
        0 => SIO_DEFAULT_CONNECT_WAIT,
        ms => Duration::from_millis(ms),
    }
}

/// Server-sent `text` cut to [`ERROR_TEXT_CHARS`] for an error's args.
pub(crate) fn error_text(text: &str) -> String {
    text.chars().take(ERROR_TEXT_CHARS).collect()
}

/// The protocol of an [`Dialect::Ext`], borrowed mutably without locking.
fn live_of(live: &mut Mutex<Box<dyn LiveProtocol>>) -> &mut dyn LiveProtocol {
    live.get_mut()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
}

/// The name of `cmd` in `session.cmd_unsupported`.
fn cmd_name(cmd: &SessionCmd) -> &'static str {
    match cmd {
        SessionCmd::Send(_) => "send",
        SessionCmd::Close { .. } => "close",
        SessionCmd::EndStream => "end_stream",
        SessionCmd::Emit(_) => "emit",
        SessionCmd::Publish(_) => "publish",
        SessionCmd::Subscribe(_) => "subscribe",
        SessionCmd::Unsubscribe { .. } => "unsubscribe",
    }
}

/// The protocol over a session's WebSocket.
pub(crate) enum Dialect {
    /// Frames as they are.
    Plain,
    Socketio(Box<SioState>),
    GraphqlWs(GqlState),
    Mqtt(Box<MqttState>),
    /// A protocol of the engine's registry; one object for the whole session, every
    /// connection included. The mutex only makes it `Sync`: the session owns it.
    Ext(Mutex<Box<dyn LiveProtocol>>),
}

/// The protocol of an [`Dialect::Ext`], borrowed through its mutex.
fn held(live: &Mutex<Box<dyn LiveProtocol>>) -> MutexGuard<'_, Box<dyn LiveProtocol>> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dialect {
    pub(crate) fn ext(live: Box<dyn LiveProtocol>) -> Dialect {
        Dialect::Ext(Mutex::new(live))
    }

    pub(crate) fn is_plain(&self) -> bool {
        matches!(self, Dialect::Plain)
    }

    /// The protocol of an [`Dialect::Ext`].
    pub(crate) fn live_mut(&mut self) -> Option<&mut dyn LiveProtocol> {
        match self {
            Dialect::Ext(live) => Some(live_of(live)),
            _ => None,
        }
    }

    /// After the WebSocket opened.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.start(now),
            Dialect::GraphqlWs(g) => g.start(now),
            Dialect::Mqtt(m) => m.start(now),
            Dialect::Ext(live) => live_of(live).start(now),
        }
    }

    /// Byte protocols (MQTT, registry protocols) take no text frames.
    pub(crate) fn on_text(&mut self, text: &str, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_text(text, now),
            Dialect::GraphqlWs(g) => g.on_text(text, now),
            Dialect::Mqtt(_) | Dialect::Ext(_) => Step::default(),
        }
    }

    pub(crate) fn on_binary(&mut self, data: &Bytes, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_binary(data, now),
            Dialect::GraphqlWs(g) => g.on_binary(data, now),
            Dialect::Mqtt(m) => m.on_bytes(data, now),
            Dialect::Ext(live) => live_of(live).on_bytes(data, now),
        }
    }

    /// Bytes read from a raw stream.
    pub(crate) fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step {
        match self {
            Dialect::Mqtt(m) => m.on_bytes(data, now),
            Dialect::Ext(live) => live_of(live).on_bytes(data, now),
            _ => Step::default(),
        }
    }

    /// A command other than a plain send, close or end of stream:
    /// `session.cmd_unsupported` on a dialect that does not speak it (emit is
    /// Socket.IO's, publish/subscribe/unsubscribe MQTT's).
    pub(crate) fn on_cmd(&mut self, cmd: &SessionCmd, now: Instant) -> Result<Step, EngineError> {
        match (self, cmd) {
            (Dialect::Ext(live), cmd) => {
                (live_of(live).on_cmd(cmd, now)).map_err(EngineError::Protocol)
            }
            (Dialect::Socketio(s), SessionCmd::Emit(emit)) => s.on_emit(emit, now),
            (Dialect::Mqtt(m), SessionCmd::Publish(publish)) => m.on_publish(publish, now),
            (Dialect::Mqtt(m), SessionCmd::Subscribe(subscribe)) => m.on_subscribe(subscribe, now),
            (Dialect::Mqtt(m), SessionCmd::Unsubscribe { filter }) => m.on_unsubscribe(filter, now),
            (_, cmd) => Err(EngineError::SessionCmdUnsupported { cmd: cmd_name(cmd) }),
        }
    }

    /// Whether a publish/subscribe/unsubscribe while the session reconnects is
    /// `session.not_open` (the dialect takes them once open) rather than
    /// `session.cmd_unsupported`.
    pub(crate) fn refused_while_reconnecting(&self) -> bool {
        match self {
            Dialect::Mqtt(_) => true,
            Dialect::Ext(live) => held(live).refused_while_reconnecting(),
            _ => false,
        }
    }

    /// The user closes the session: what the protocol says before the close frame.
    pub(crate) fn on_close(&mut self) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_close(),
            Dialect::GraphqlWs(g) => g.on_close(),
            Dialect::Mqtt(m) => m.on_close(),
            Dialect::Ext(live) => live_of(live).on_close(),
        }
    }

    /// At [`Self::deadline`].
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_tick(now),
            Dialect::GraphqlWs(g) => g.on_tick(now),
            Dialect::Mqtt(m) => m.on_tick(now),
            Dialect::Ext(live) => live_of(live).on_tick(now),
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        match self {
            Dialect::Plain => None,
            Dialect::Socketio(s) => s.deadline(),
            Dialect::GraphqlWs(g) => g.deadline(),
            Dialect::Mqtt(m) => m.deadline(),
            Dialect::Ext(live) => held(live).deadline(),
        }
    }

    /// The connection was lost: the rows of what it will never answer (Socket.IO acks,
    /// what a registry protocol keeps for the next connection).
    pub(crate) fn on_lost(&mut self) -> Vec<Row> {
        match self {
            Dialect::Socketio(s) => s.on_lost(),
            Dialect::Ext(live) => live_of(live).on_lost(),
            _ => Vec::new(),
        }
    }

    /// How a close frame of the server ends the session: graphql-ws rejects a
    /// subscription with a 4400–4999 code (4400, 4401, 4403, 4429, 4500 …).
    pub(crate) fn server_close(&self, code: Option<u16>, reason: &str) -> Option<EngineError> {
        match (self, code) {
            (Dialect::GraphqlWs(_), Some(code @ 4400..=4999)) => {
                Some(EngineError::GraphqlSubscriptionRejected {
                    code,
                    reason: error_text(reason),
                })
            }
            _ => None,
        }
    }
}
