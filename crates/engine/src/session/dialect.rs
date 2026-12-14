//! The seam between a live WebSocket and the protocol spoken over it: a dialect
//! turns frames and emits into frames to write, log rows and session events.

use std::time::{Duration, Instant};

use sendrook_model::{
    Body, CloseBy, GraphqlWsProtocol, MessageDir, MessageKind, MqttPublish, MqttSubscribe, Request,
    RequestKind, SioEmit,
};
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
}

impl Kind {
    /// The dialect of `request`: a GraphQL request opens a session only for a
    /// subscription (`send.kind_unsupported` otherwise).
    pub(crate) fn of(request: &Request) -> Result<Kind, EngineError> {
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

/// The protocol over a session's WebSocket.
pub(crate) enum Dialect {
    /// Frames as they are.
    Plain,
    Socketio(Box<SioState>),
    GraphqlWs(GqlState),
    Mqtt(Box<MqttState>),
}

/// What one input to a dialect produced.
#[derive(Debug, Default)]
pub(crate) struct Step {
    pub out: Vec<WsOut>,
    pub rows: Vec<Row>,
    pub event: Option<DialectEvent>,
}

/// A frame to write on the WebSocket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WsOut {
    Text(String),
    /// A binary frame on a WebSocket; the bytes as they are on a raw stream.
    Binary(Vec<u8>),
    Close(u16, String),
}

/// One message log row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub dir: MessageDir,
    pub kind: MessageKind,
    pub preview: String,
    /// The frame or packet as sent or received.
    pub raw: String,
    /// The bytes on the wire: `raw` and any binary attachments.
    pub size: u64,
    pub event: Option<String>,
    pub ack_id: Option<u64>,
    pub op_id: Option<String>,
    /// `raw` is base64 of the bytes.
    pub binary: bool,
    pub topic: Option<String>,
    pub qos: Option<u8>,
    pub retain: Option<bool>,
    pub packet_id: Option<u16>,
}

impl Dialect {
    pub(crate) fn is_plain(&self) -> bool {
        matches!(self, Dialect::Plain)
    }

    /// After the WebSocket opened.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.start(now),
            Dialect::GraphqlWs(g) => g.start(now),
            Dialect::Mqtt(m) => m.start(now),
        }
    }

    pub(crate) fn on_text(&mut self, text: &str, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_text(text, now),
            Dialect::GraphqlWs(g) => g.on_text(text, now),
            Dialect::Mqtt(_) => Step::default(),
        }
    }

    pub(crate) fn on_binary(&mut self, data: &Bytes, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_binary(data, now),
            Dialect::GraphqlWs(g) => g.on_binary(data, now),
            Dialect::Mqtt(m) => m.on_bytes(data, now),
        }
    }

    /// Bytes read from a raw stream.
    pub(crate) fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step {
        match self {
            Dialect::Mqtt(m) => m.on_bytes(data, now),
            _ => Step::default(),
        }
    }

    /// `session.cmd_unsupported` except on Socket.IO.
    pub(crate) fn on_emit(&mut self, emit: &SioEmit, now: Instant) -> Result<Step, EngineError> {
        match self {
            Dialect::Socketio(s) => s.on_emit(emit, now),
            _ => Err(EngineError::SessionCmdUnsupported { cmd: "emit" }),
        }
    }

    /// `session.cmd_unsupported` on dialects that do not speak MQTT.
    pub(crate) fn on_publish(
        &mut self,
        publish: &MqttPublish,
        now: Instant,
    ) -> Result<Step, EngineError> {
        match self {
            Dialect::Mqtt(m) => m.on_publish(publish, now),
            _ => Err(EngineError::SessionCmdUnsupported { cmd: "publish" }),
        }
    }

    /// `session.cmd_unsupported` on dialects that do not speak MQTT.
    pub(crate) fn on_subscribe(
        &mut self,
        subscribe: &MqttSubscribe,
        now: Instant,
    ) -> Result<Step, EngineError> {
        match self {
            Dialect::Mqtt(m) => m.on_subscribe(subscribe, now),
            _ => Err(EngineError::SessionCmdUnsupported { cmd: "subscribe" }),
        }
    }

    /// `session.cmd_unsupported` on dialects that do not speak MQTT.
    pub(crate) fn on_unsubscribe(
        &mut self,
        filter: &str,
        now: Instant,
    ) -> Result<Step, EngineError> {
        match self {
            Dialect::Mqtt(m) => m.on_unsubscribe(filter, now),
            _ => Err(EngineError::SessionCmdUnsupported { cmd: "unsubscribe" }),
        }
    }

    /// The user closes the session: what the protocol says before the close frame.
    pub(crate) fn on_close(&mut self) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_close(),
            Dialect::GraphqlWs(g) => g.on_close(),
            Dialect::Mqtt(m) => m.on_close(),
        }
    }

    /// At [`Self::deadline`].
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        match self {
            Dialect::Plain => Step::default(),
            Dialect::Socketio(s) => s.on_tick(now),
            Dialect::GraphqlWs(g) => g.on_tick(now),
            Dialect::Mqtt(m) => m.on_tick(now),
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        match self {
            Dialect::Plain => None,
            Dialect::Socketio(s) => s.deadline(),
            Dialect::GraphqlWs(g) => g.deadline(),
            Dialect::Mqtt(m) => m.deadline(),
        }
    }

    /// The connection was lost: the rows of what it will never answer (Socket.IO acks).
    pub(crate) fn on_lost(&mut self) -> Vec<Row> {
        match self {
            Dialect::Socketio(s) => s.on_lost(),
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

/// A change of the session's state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DialectEvent {
    /// The protocol handshake completed.
    Open { sid: Option<String> },
    /// The protocol ended the session; `reconnect` when it may be reopened.
    End { by: CloseBy, reconnect: bool },
}
