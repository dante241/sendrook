//! Request kinds beyond plain HTTP (GraphQL, WebSocket, SSE) and the live-session DTOs.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Extra, SentRequest, Timing, TlsInfo};

/// What a request file describes; `Http` is the default and is not written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    #[default]
    Http,
    Graphql,
    Websocket,
    Sse,
}

impl RequestKind {
    pub fn is_http(&self) -> bool {
        matches!(self, Self::Http)
    }

    /// The workspace format version a request of this kind needs, if above the base.
    pub fn min_format_version(&self) -> Option<u32> {
        (!self.is_http()).then_some(7)
    }
}

/// Connection settings and saved messages of a WebSocket/SSE request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RealtimeSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<SavedMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ping_interval_s: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnect: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A named message kept with a WebSocket request, ready to send again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedMessage {
    pub name: String,
    pub format: MessageFormat,
    pub text: String,
}

/// How the text of a message is read: sent as is, checked as JSON, or decoded from base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MessageFormat {
    Text,
    Json,
    /// Base64 text.
    Binary,
}

/// Introspected schema of a GraphQL endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlSchemaInfo {
    pub fetched_unix_ms: u64,
    pub type_count: u32,
    /// `data.__schema` of the introspection response as JSON text.
    pub schema_json: String,
}

/// One event of a live WebSocket/SSE session.
// `Open` comes once per connection; boxing it would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionEvent {
    Open {
        handshake: SessionHandshake,
    },
    Message(SessionMessage),
    Reconnecting {
        attempt: u32,
        delay_ms: u64,
    },
    Closed {
        code: Option<u16>,
        reason: Option<String>,
        by: CloseBy,
    },
}

/// The request sent and the response head that opened a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SessionHandshake {
    pub sent: SentRequest,
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub timing: Timing,
    pub tls: Option<TlsInfo>,
    pub subprotocol: Option<String>,
    pub warnings: Vec<Diagnostic>,
}

/// One row of a session's message log; the full body is fetched by `seq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SessionMessage {
    pub seq: u64,
    pub dir: MessageDir,
    pub at_unix_us: u64,
    pub kind: MessageKind,
    /// Text, or base64 for `Binary`; at most the first 64 KiB of the message.
    pub preview: String,
    pub size: u64,
    pub sse_event: Option<String>,
    pub sse_id: Option<String>,
}

/// Whether a logged message was sent, received, or is a note of the session itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MessageDir {
    Sent,
    Received,
    Info,
}

/// What a logged message is: a WebSocket frame, an SSE event or comment, or a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// The info row logged after each `SessionEvent::Open`; its preview is the agreed
    /// subprotocol (empty when none).
    Open,
    Text,
    Binary,
    Ping,
    Pong,
    Close,
    Event,
    Comment,
    Reconnect,
}

/// Who ended a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CloseBy {
    Client,
    Server,
    Error { error: ErrorInfo },
    Cancelled,
}

/// A message to send on a live session (`Binary` = base64 text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OutgoingMessage {
    pub format: MessageFormat,
    pub text: String,
}

/// What a live session is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SessionCmd {
    Send(OutgoingMessage),
    Close {
        code: Option<u16>,
        reason: Option<String>,
    },
}

/// Full body of one logged message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MessageBody {
    pub format: MessageFormat,
    pub data: String,
    pub size: u64,
    pub truncated: bool,
}
