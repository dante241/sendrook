//! The protocol contract: what each request kind can do, the traits a protocol
//! implements to drive a live session, the registry of protocols, and the message
//! log types a live session produces.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::{
    Auth, CloseBy, Diagnostic, MessageDir, MessageKind, Request, RequestKind, ResolvedRequest,
    SessionCmd,
};

/// Longest `preview` of a logged message, in bytes.
pub const PREVIEW_BYTES: usize = 65_536;

/// What a request kind supports, independent of a single request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolCapabilities {
    /// Sent once with a response (the send path).
    pub one_shot_send: bool,
    /// Opened as a live session.
    pub live_session: bool,
    /// The session only receives; it takes no messages to send.
    pub receive_only: bool,
    /// The server sets the reconnect wait (`retry`).
    pub server_retry: bool,
    /// The session answers WebSocket pings.
    pub ws_ping: bool,
    /// Reconnects by default when the connection is lost.
    pub reconnect_default: bool,
}

impl RequestKind {
    /// The fixed capabilities of this kind.
    pub const fn capabilities(self) -> ProtocolCapabilities {
        use RequestKind::*;
        ProtocolCapabilities {
            one_shot_send: matches!(self, Http | Graphql | Soap),
            live_session: matches!(self, Websocket | Sse | Socketio | Mqtt),
            receive_only: matches!(self, Sse),
            server_retry: matches!(self, Sse),
            ws_ping: matches!(self, Websocket),
            reconnect_default: matches!(self, Sse | Socketio | Mqtt),
        }
    }
}

/// An error of a protocol, with its stable code and message arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolError {
    pub code: &'static str,
    pub args: Vec<(&'static str, String)>,
    pub message: String,
    pub user_fixable: bool,
}

/// What a live protocol runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// A raw byte stream.
    Stream,
    /// The frames of a WebSocket.
    WebSocket,
}

/// The answer of a protocol to the bytes read during its handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandshakeAnswer {
    /// More bytes are needed.
    Pending,
    /// The handshake completed.
    Accepted {
        sent_body: Option<u64>,
        reason: String,
        headers: Vec<(String, String)>,
        subprotocol: Option<String>,
        /// The row of the answer, logged after the handshake's.
        row: Option<Row>,
    },
    /// The server asked to try again; the row is logged.
    Retry(Row),
    /// The server refused the session.
    Refused {
        error: ProtocolError,
        first_keeps_entry: bool,
    },
}

/// What a protocol may read and adjust before it connects.
pub struct SetupCx<'a> {
    pub request: &'a mut ResolvedRequest,
    pub auth: &'a Auth,
    pub secrets: &'a mut Vec<String>,
    pub warnings: &'a mut Vec<Diagnostic>,
    /// The request of this connection, interpolated.
    pub spec: &'a Request,
}

/// One live session of a protocol, driven by the engine.
pub trait LiveProtocol: Send {
    fn setup(&mut self, cx: SetupCx<'_>) -> Result<Transport, ProtocolError>;
    /// The handshake bytes to write and their log row.
    fn handshake(&mut self) -> Result<(Vec<u8>, Row), ProtocolError>;
    /// Bytes read while the handshake waits for its answer.
    fn on_handshake_bytes(&mut self, buf: &mut Vec<u8>) -> Result<HandshakeAnswer, ProtocolError>;
    /// How long the engine waits for the handshake answer.
    fn handshake_wait(&self) -> Option<Duration>;
    /// The error when no handshake answer came within `waited`.
    fn handshake_timeout_error(&self, waited: Duration) -> ProtocolError;
    fn start(&mut self, now: Instant) -> Step;
    fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step;
    fn on_cmd(&mut self, cmd: &SessionCmd, now: Instant) -> Result<Step, ProtocolError>;
    /// The user closes the session.
    fn on_close(&mut self) -> Step;
    /// At [`Self::deadline`].
    fn on_tick(&mut self, now: Instant) -> Step;
    fn deadline(&self) -> Option<Instant>;
    /// The connection was lost: the rows of what it will never answer.
    fn on_lost(&mut self) -> Vec<Row>;
    fn refused_while_reconnecting(&self) -> bool;
}

/// A protocol of one request kind.
pub trait Protocol: Send + Sync {
    fn kind(&self) -> RequestKind;
    /// Whether a lost session of `request` reconnects.
    fn reconnect(&self, request: &Request) -> bool;
    fn validate(&self, request: &Request) -> Result<(), ProtocolError>;
    fn session(&self, spec: &Request) -> Box<dyn LiveProtocol>;
}

/// The protocols an engine can open, at most one per request kind.
#[derive(Clone, Default)]
pub struct ProtocolRegistry {
    protocols: Vec<Arc<dyn Protocol>>,
}

impl ProtocolRegistry {
    /// Adds `p`, replacing the protocol of the same kind.
    pub fn register(&mut self, p: Arc<dyn Protocol>) -> &mut Self {
        let kind = p.kind();
        match self.protocols.iter_mut().find(|q| q.kind() == kind) {
            Some(slot) => *slot = p,
            None => self.protocols.push(p),
        }
        self
    }

    pub fn get(&self, k: RequestKind) -> Option<&Arc<dyn Protocol>> {
        self.protocols.iter().find(|p| p.kind() == k)
    }
}

/// What one input to a session produced.
#[derive(Debug, Default)]
pub struct Step {
    pub out: Vec<WsOut>,
    pub rows: Vec<Row>,
    pub event: Option<DialectEvent>,
}

/// A frame to write on the WebSocket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsOut {
    Text(String),
    /// A binary frame on a WebSocket; the bytes as they are on a raw stream.
    Binary(Vec<u8>),
    Close(u16, String),
}

/// One message log row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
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

/// A change of the session's state.
#[derive(Debug, Clone, PartialEq)]
pub enum DialectEvent {
    /// The protocol handshake completed.
    Open { sid: Option<String> },
    /// The protocol ended the session; `reconnect` when it may be reopened.
    End { by: CloseBy, reconnect: bool },
}

/// Text (cut to `max` bytes) or base64 of the leading bytes that encode within `max`,
/// and how many bytes of `data` it shows.
pub fn shown(binary: bool, data: &[u8], max: usize) -> (String, usize) {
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

/// `text` cut to at most `max` bytes on a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
