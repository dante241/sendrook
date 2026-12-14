//! Request kinds beyond plain HTTP (GraphQL, WebSocket, SSE, gRPC, MCP, Socket.IO)
//! and the live-session DTOs.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Extra, KeyValue, SentRequest, Timing, TlsInfo};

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
    Grpc,
    Mcp,
    #[serde(rename = "socketio")]
    Socketio,
}

impl RequestKind {
    pub fn is_http(&self) -> bool {
        matches!(self, Self::Http)
    }

    /// The workspace format version a request of this kind needs, if above the base.
    pub fn min_format_version(&self) -> Option<u32> {
        match self {
            Self::Http => None,
            Self::Graphql | Self::Websocket | Self::Sse => Some(7),
            Self::Grpc | Self::Mcp => Some(8),
            Self::Socketio => Some(9),
        }
    }
}

/// How a GraphQL subscription reaches its server over WebSocket.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GraphqlWsSpec {
    /// WebSocket URL; empty = the request URL (`http`→`ws`, `https`→`wss`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "GraphqlWsProtocol::is_auto")]
    pub protocol: GraphqlWsProtocol,
    /// JSON object text of the `connection_init` payload; may hold templates.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub init_payload: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The GraphQL-over-WebSocket subprotocol: `Auto` lets the server choose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GraphqlWsProtocol {
    #[default]
    Auto,
    /// `graphql-transport-ws` (the graphql-ws library).
    TransportWs,
    /// `graphql-ws` (subscriptions-transport-ws).
    Legacy,
}

impl GraphqlWsProtocol {
    pub fn is_auto(&self) -> bool {
        matches!(self, Self::Auto)
    }
}

/// A saved Socket.IO connection: path, CONNECT auth, listeners and saved emits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SocketioSpec {
    /// Engine.IO path; empty = `/socket.io/`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// JSON object text sent with CONNECT; may hold templates.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub auth: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listeners: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<SavedEmit>,
    /// `None` = reconnect on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnect: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A saved Socket.IO emit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedEmit {
    pub name: String,
    pub event: String,
    /// JSON array text of the arguments (no templates).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub args: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ack: bool,
}

/// One Socket.IO emit on a live session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SioEmit {
    pub event: String,
    /// JSON array text; empty = `[]`.
    pub args: String,
    pub ack: bool,
}

/// A saved gRPC call: where the descriptors come from, the method and the message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GrpcSpec {
    #[serde(default)]
    pub source: GrpcSource,
    /// `pkg.Service/Method`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method: String,
    /// JSON text of the request message; may hold templates.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Where a gRPC request gets its service descriptors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GrpcSource {
    /// Asked from the server through gRPC server reflection.
    #[default]
    Reflection,
    /// Compiled from local `.proto` files.
    Proto {
        /// `.proto` files to compile, relative to the workspace root.
        files: Vec<String>,
        /// Extra directories searched for `import`s, relative to the workspace root.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        import_paths: Vec<String>,
    },
}

/// A saved MCP connection and the call last prepared on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpSpec {
    pub transport: McpTransport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<McpCall>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// How Sendrook reaches an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum McpTransport {
    /// A local command speaking JSON-RPC on stdin/stdout.
    Stdio {
        /// Command line to start; may hold templates.
        command: String,
        /// Variables added to the child's environment.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<KeyValue>,
        /// Working directory of the child; the workspace root when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(flatten)]
        extra: Extra,
    },
    /// Streamable HTTP at the request URL.
    Http {
        #[serde(flatten)]
        extra: Extra,
    },
}

impl McpTransport {
    /// `Stdio` running `command`, without env, cwd or extra keys.
    pub fn stdio(command: impl Into<String>) -> Self {
        Self::Stdio {
            command: command.into(),
            env: vec![],
            cwd: None,
            extra: Extra::new(),
        }
    }

    /// `Http` without extra keys.
    pub fn http() -> Self {
        Self::Http {
            extra: Extra::new(),
        }
    }
}

/// One tool call, resource read or prompt get on an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpCall {
    pub kind: McpCallKind,
    /// Tool or prompt name; the URI for a resource.
    pub name: String,
    /// JSON text of the arguments; may hold templates.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arguments: String,
}

/// Which MCP capability a call uses: `tools/call`, `resources/read` or `prompts/get`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum McpCallKind {
    Tool,
    Resource,
    Prompt,
}

/// The services of a descriptor pool, sorted by service name then declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GrpcServices {
    pub fetched_unix_ms: u64,
    pub services: Vec<GrpcServiceInfo>,
}

/// One gRPC service and its methods in declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GrpcServiceInfo {
    /// Fully qualified name, `pkg.Service`.
    pub name: String,
    pub methods: Vec<GrpcMethodInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GrpcMethodInfo {
    /// Short method name, `Method`.
    pub name: String,
    /// `pkg.Service/Method`, the value saved in `GrpcSpec.method`.
    pub path: String,
    pub kind: GrpcMethodKind,
    /// Fully qualified request message type, `pkg.Request`.
    pub input: String,
    /// Fully qualified response message type, `pkg.Reply`.
    pub output: String,
}

/// Which side of a gRPC method streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GrpcMethodKind {
    /// One request, one response.
    Unary,
    /// One request, a stream of responses.
    Server,
    /// A stream of requests, one response.
    Client,
    /// Streams both ways.
    Bidi,
}

/// Final status of a gRPC call; `name` is the standard code name (`OK`, `CANCELLED`, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GrpcStatus {
    pub code: u32,
    pub name: String,
    pub message: String,
    pub trailers: Vec<(String, String)>,
    pub details_json: Option<String>,
    /// When the status arrived (µs since the Unix epoch, the clock of `SessionMessage.at_unix_us`).
    pub at_unix_us: u64,
}

/// What an MCP server said about itself on connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpServerInfo {
    pub era: McpEra,
    pub protocol_version: String,
    pub name: String,
    pub version: String,
    pub tools: bool,
    pub resources: bool,
    pub prompts: bool,
    pub instructions: Option<String>,
}

/// Which MCP handshake the server answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum McpEra {
    /// `server/discover`, the current protocol revision.
    Modern,
    /// `initialize`, an older revision the server negotiated.
    Legacy,
}

/// One tool, resource or prompt of an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpEntry {
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Tool: `inputSchema`; prompt: a JSON Schema object built from its arguments.
    pub schema_json: Option<String>,
    pub uri: Option<String>,
    pub mime_type: Option<String>,
    pub destructive: bool,
    pub read_only: bool,
}

/// The answer to an `McpCall`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpCallResult {
    /// Pretty JSON, 2-space indent.
    pub result_json: String,
    /// The tool reported a failure (`isError: true`) inside a successful reply.
    pub is_error: bool,
    /// The server asks for more input before it can finish (`resultType: input_required`).
    pub input_required: bool,
    /// Time from sending the request to its reply, rounded up, at least 1.
    pub elapsed_ms: u64,
}

/// JSON-RPC facts of a logged MCP line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RpcInfo {
    pub method: Option<String>,
    pub id: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub error_code: Option<i64>,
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
    /// Final status of a gRPC call.
    Status(GrpcStatus),
    /// An MCP session finished its handshake.
    Ready {
        server: McpServerInfo,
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
    /// When the handshake completed (µs since the Unix epoch, the clock of
    /// `SessionMessage.at_unix_us`).
    pub at_unix_us: u64,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpc: Option<RpcInfo>,
    /// Socket.IO event name, or the graphql-ws message type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    /// Socket.IO ack id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ack_id: Option<u64>,
    /// graphql-ws operation id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op_id: Option<String>,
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
    /// A gRPC message; preview = one-line JSON.
    Data,
    /// A JSON-RPC line, verbatim.
    Rpc,
    /// A stderr line of a stdio server (≤ 4 KiB).
    Stderr,
    /// A Socket.IO ack.
    Ack,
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
    /// Half-closes the request stream of a client/bidi gRPC call.
    EndStream,
    /// Emits a Socket.IO event.
    Emit(SioEmit),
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
