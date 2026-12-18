//! The MCP server side of the protocol: JSON-RPC dispatch of one server over
//! Streamable HTTP requests (`answer_http`) and newline-delimited stdio
//! (`serve_lines`). Host, origin, token and size checks belong to the caller.

mod legacy;

use std::collections::HashMap;
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::stream::{self, FuturesUnordered};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

pub use crate::client::VERSION_KEY;

use crate::client::CLIENT_INFO_KEY;
use crate::transport::MAX_MESSAGE_BYTES;

/// Protocol versions the server speaks, newest first.
pub const SUPPORTED_VERSIONS: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];
/// Most legacy sessions kept at once.
pub const MAX_SESSIONS: usize = 32;
/// How long a client may cache `tools/list`, in milliseconds.
pub const LIST_TTL_MS: u64 = 60_000;

/// The version of the modern era: no session, `_meta` on every request.
const MODERN: &str = SUPPORTED_VERSIONS[0];
/// The oldest version whose tool results carry `structuredContent`.
const STRUCTURED_SINCE: &str = "2025-06-18";
/// Longest line `serve_lines` reads; a longer one is a parse error.
const LINE_CAP: usize = MAX_MESSAGE_BYTES as usize;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;

/// A boxed `Send` future, so implementers of [`Tools`] need no futures crate.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One tool as `tools/list` describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub title: String,
    pub description: String,
    pub input_schema: Value,
    pub output_schema: Value,
    pub annotations: Value,
}

/// What a tool call answers: the structured content and whether it is an error.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub structured: Value,
    pub is_error: bool,
}

/// A call the dispatcher answers with JSON-RPC `-32602`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    UnknownTool(String),
    InvalidParams(String),
}

/// Context of one tool call: who calls, when it stops mattering, and the main
/// window label of a call made inside the app (`None` for every other caller).
#[derive(Debug, Clone)]
pub struct CallCx {
    pub client: String,
    pub cancel: CancellationToken,
    pub origin: Option<String>,
}

/// The tools a server offers.
pub trait Tools: Send + Sync {
    fn list(&self) -> Vec<ToolDef>;
    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>>;
}

/// What the server says about itself in `initialize` and `server/discover`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    pub instructions: Option<String>,
}

/// One HTTP request to the MCP endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpIn {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

/// The answer to an [`HttpIn`]; `client` is the client name seen in the request or in
/// the `initialize` of its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpOut {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub client: Option<String>,
}

/// Answers JSON-RPC messages with the given tools; never sends a request to the client.
pub struct Dispatcher {
    tools: Arc<dyn Tools>,
    info: ServerInfo,
    new_session_id: Box<dyn Fn() -> String + Send + Sync>,
    sessions: legacy::Sessions,
}

impl Dispatcher {
    pub fn new(
        tools: Arc<dyn Tools>,
        info: ServerInfo,
        new_session_id: Box<dyn Fn() -> String + Send + Sync>,
    ) -> Self {
        Self {
            tools,
            info,
            new_session_id,
            sessions: legacy::Sessions::default(),
        }
    }

    /// Answers one HTTP request; the response is always `application/json`.
    pub async fn answer_http(&self, req: HttpIn, cancel: CancellationToken) -> HttpOut {
        if req.path != "/mcp" {
            return http(Reply::empty(404), None);
        }
        if req.method == "DELETE"
            && let Some(session) = header(&req.headers, "mcp-session-id")
        {
            return self.end_session(session);
        }
        if req.method != "POST" {
            let mut out = http(Reply::empty(405), None);
            out.headers.push(("Allow".to_owned(), "POST".to_owned()));
            return out;
        }
        let Ok(value) = serde_json::from_slice::<Value>(&req.body) else {
            return http(Reply::error(Value::Null, PARSE_ERROR, "Parse error"), None);
        };
        let header_version = header(&req.headers, "mcp-protocol-version");
        if let Some(version) = header_version
            && !SUPPORTED_VERSIONS.contains(&version)
        {
            return http(unsupported(id_of(&value)), None);
        }
        if let Value::Array(items) = value {
            return self.batch_http(items, &req.headers, cancel).await;
        }
        let message = match Message::parse(value) {
            Ok(Message::Response) => return http(Reply::empty(202), None),
            Ok(message) => message,
            Err(reply) => return http(reply, None),
        };
        let client = message.client();
        let body_version = message.version();
        let modern = match (header_version, body_version) {
            (Some(h), Some(b)) => Some(h == b && h == MODERN),
            (Some(h), None) if h != MODERN => None,
            (None, None) => None,
            _ => Some(false),
        };
        let Some(modern) = modern else {
            return self.legacy_http(message, &req.headers, cancel).await;
        };
        if !modern || !message.headers_match(&req.headers) {
            let reply = Reply::error(
                message.id(),
                HEADER_MISMATCH,
                "Headers do not match the body",
            );
            return http(reply, client);
        }
        match message {
            Message::Request(request) => {
                let reply = self.dispatch(request, MODERN, None, cancel).await;
                http(reply, client)
            }
            _ => http(Reply::empty(202), client),
        }
    }

    /// Serves one session over newline-delimited JSON until `reader` ends or `cancel` fires;
    /// legacy lines share one implicit session opened by their `initialize`.
    pub async fn serve_lines<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
        &self,
        reader: R,
        mut writer: W,
        cancel: CancellationToken,
    ) -> std::io::Result<()> {
        let mut lines = pin!(stream::unfold(reader, |mut reader| async move {
            crate::stdio::read_line(&mut reader, LINE_CAP)
                .await
                .map(|line| (line, reader))
        }));
        let mut calls: FuturesUnordered<BoxFuture<'_, (String, Option<Value>)>> =
            FuturesUnordered::new();
        let mut pending: HashMap<String, CancellationToken> = HashMap::new();
        let mut open = true;
        let mut session: Option<(&'static str, Option<String>)> = None;
        loop {
            if !open && calls.is_empty() {
                return Ok(());
            }
            tokio::select! {
                () = cancel.cancelled() => return Ok(()),
                Some((key, answer)) = calls.next(), if !calls.is_empty() => {
                    pending.remove::<String>(&key);
                    if let Some(message) = answer {
                        write_line(&mut writer, &message).await?;
                    }
                }
                line = lines.next(), if open => {
                    let Some((line, bytes)) = line else {
                        open = false;
                        continue;
                    };
                    if line.iter().all(u8::is_ascii_whitespace) {
                        continue;
                    }
                    let value = match serde_json::from_slice::<Value>(&line) {
                        Ok(value) if bytes == line.len() as u64 => value,
                        _ => {
                            let reply = Reply::error(Value::Null, PARSE_ERROR, "Parse error");
                            write_line(&mut writer, &reply.body).await?;
                            continue;
                        }
                    };
                    if let Value::Array(items) = value {
                        if let Some((legacy::OLDEST, client)) = &session {
                            let (client, token) = (client.clone(), cancel.clone());
                            calls.push(Box::pin(async move {
                                (String::new(), self.batch(items, client, token).await)
                            }));
                        } else {
                            write_line(&mut writer, &legacy::not_a_batch().body).await?;
                        }
                        continue;
                    }
                    let message = match Message::parse(value) {
                        Ok(message) => message,
                        Err(reply) => {
                            write_line(&mut writer, &reply.body).await?;
                            continue;
                        }
                    };
                    if let Message::Notification { method, params } = &message
                        && method == "notifications/cancelled"
                    {
                        if let Some(token) = pending.get(&params["requestId"].to_string()) {
                            token.cancel();
                        }
                        continue;
                    }
                    match message.version() {
                        Some(MODERN) => {}
                        Some(version) if !SUPPORTED_VERSIONS.contains(&version) => {
                            if let Message::Request(request) = &message {
                                let reply = unsupported(request.id.clone());
                                write_line(&mut writer, &reply.body).await?;
                            }
                            continue;
                        }
                        _ => {
                            let Message::Request(request) = message else {
                                continue;
                            };
                            if let Some(opened) = legacy::initialize(&request) {
                                let reply = self.initialize_reply(request.id, opened.0);
                                session = Some(opened);
                                write_line(&mut writer, &reply.body).await?;
                                continue;
                            }
                            let Some((version, client)) = &session else {
                                let reply =
                                    Reply::error(request.id, INVALID_REQUEST, "No session");
                                write_line(&mut writer, &reply.body).await?;
                                continue;
                            };
                            let key = request.id.to_string();
                            let token = cancel.child_token();
                            pending.insert(key.clone(), token.clone());
                            let client = client.clone();
                            calls.push(Box::pin(self.call_line(key, request, version, client, token)));
                            continue;
                        }
                    }
                    if let Message::Request(request) = message {
                        let key = request.id.to_string();
                        let token = cancel.child_token();
                        pending.insert(key.clone(), token.clone());
                        calls.push(Box::pin(self.call_line(key, request, MODERN, None, token)));
                    }
                }
            }
        }
    }

    /// One request of `serve_lines` with its key; no answer once it was cancelled.
    async fn call_line(
        &self,
        key: String,
        request: Request,
        version: &'static str,
        client: Option<String>,
        token: CancellationToken,
    ) -> (String, Option<Value>) {
        let reply = self.dispatch(request, version, client, token.clone()).await;
        let answer = Reply::message(reply).filter(|_| !token.is_cancelled());
        (key, answer)
    }

    /// Answers `request` in protocol `version`; `client` names the caller when the
    /// request itself does not.
    async fn dispatch(
        &self,
        request: Request,
        version: &str,
        client: Option<String>,
        cancel: CancellationToken,
    ) -> Reply {
        let Request { id, method, params } = request;
        let result = match method.as_str() {
            "server/discover" if version == MODERN => Ok(self.discover()),
            "ping" if version != MODERN => Ok(json!({})),
            "tools/list" => Ok(self.tools_list()),
            "tools/call" => self.tools_call(&params, version, client, cancel).await,
            _ => {
                let mut reply = Reply::error(id, METHOD_NOT_FOUND, "Method not found");
                if version != MODERN {
                    reply.status = 200;
                }
                return reply;
            }
        };
        match result {
            Ok(mut result) => {
                if version == MODERN {
                    result["resultType"] = json!("complete");
                }
                Reply::ok(json!({"jsonrpc": "2.0", "id": id, "result": result}))
            }
            Err(message) => Reply::error(id, INVALID_PARAMS, &message),
        }
    }

    fn discover(&self) -> Value {
        let mut result = json!({
            "supportedVersions": SUPPORTED_VERSIONS,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": self.info.name, "version": self.info.version},
        });
        if let Some(instructions) = &self.info.instructions {
            result["instructions"] = json!(instructions);
        }
        result
    }

    fn tools_list(&self) -> Value {
        let tools: Vec<Value> = self
            .tools
            .list()
            .into_iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "title": tool.title,
                    "description": tool.description,
                    "inputSchema": tool.input_schema,
                    "outputSchema": tool.output_schema,
                    "annotations": tool.annotations,
                })
            })
            .collect();
        json!({"tools": tools, "ttlMs": LIST_TTL_MS, "cacheScope": "private"})
    }

    /// The result of `tools/call`, or the message of its `-32602` error.
    async fn tools_call(
        &self,
        params: &Value,
        version: &str,
        client: Option<String>,
        cancel: CancellationToken,
    ) -> Result<Value, String> {
        let Some(name) = params["name"].as_str() else {
            return Err("Missing tool name".to_owned());
        };
        let args = match &params["arguments"] {
            Value::Null => json!({}),
            args @ Value::Object(_) => args.clone(),
            _ => return Err("Tool arguments must be an object".to_owned()),
        };
        let cx = CallCx {
            client: client_name(params).or(client).unwrap_or_default(),
            cancel,
            origin: None,
        };
        let result = self.tools.call(name, args, cx).await.map_err(|e| match e {
            CallError::UnknownTool(name) => format!("Unknown tool: {name}"),
            CallError::InvalidParams(message) => message,
        })?;
        let mut answer = json!({
            "content": [{"type": "text", "text": result.structured.to_string()}],
        });
        if version >= STRUCTURED_SINCE {
            answer["structuredContent"] = result.structured;
        }
        if result.is_error {
            answer["isError"] = json!(true);
        }
        Ok(answer)
    }
}

/// One JSON-RPC request.
struct Request {
    id: Value,
    method: String,
    params: Value,
}

/// One well-formed incoming JSON-RPC message.
enum Message {
    Request(Request),
    Notification { method: String, params: Value },
    Response,
}

impl Message {
    /// Sorts `value` into a message; a malformed one is answered with `-32600`.
    fn parse(value: Value) -> Result<Message, Reply> {
        let Value::Object(mut object) = value else {
            return Err(Reply::error(
                Value::Null,
                INVALID_REQUEST,
                "Invalid Request",
            ));
        };
        let id = object.remove("id");
        let valid_id = id
            .as_ref()
            .is_some_and(|id| id.is_string() || id.is_number());
        let invalid = |id: Option<Value>| {
            let id = id.filter(|_| valid_id).unwrap_or(Value::Null);
            Err(Reply::error(id, INVALID_REQUEST, "Invalid Request"))
        };
        if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return invalid(id);
        }
        match object.remove("method") {
            Some(Value::String(method)) => {
                let params = object.remove("params").unwrap_or(Value::Null);
                match id {
                    None => Ok(Message::Notification { method, params }),
                    Some(id) if valid_id => Ok(Message::Request(Request { id, method, params })),
                    Some(_) => invalid(None),
                }
            }
            None if valid_id && (object.contains_key("result") || object.contains_key("error")) => {
                Ok(Message::Response)
            }
            _ => invalid(id),
        }
    }

    fn id(&self) -> Value {
        match self {
            Message::Request(request) => request.id.clone(),
            _ => Value::Null,
        }
    }

    fn method_params(&self) -> Option<(&str, &Value)> {
        match self {
            Message::Request(Request { method, params, .. })
            | Message::Notification { method, params } => Some((method, params)),
            Message::Response => None,
        }
    }

    /// The protocol version in the modern `_meta`.
    fn version(&self) -> Option<&str> {
        self.method_params()
            .and_then(|(_, params)| params["_meta"][VERSION_KEY].as_str())
    }

    /// The client name in the modern `_meta`.
    fn client(&self) -> Option<String> {
        self.method_params()
            .and_then(|(_, params)| client_name(params))
    }

    /// Whether `Mcp-Method` and `Mcp-Name`, when sent, say what the body says.
    fn headers_match(&self, headers: &[(String, String)]) -> bool {
        let Some((method, params)) = self.method_params() else {
            return true;
        };
        let name = match method {
            "tools/call" | "prompts/get" => params["name"].as_str(),
            "resources/read" => params["uri"].as_str(),
            _ => None,
        };
        header(headers, "mcp-method").is_none_or(|h| h == method)
            && header(headers, "mcp-name").is_none_or(|h| Some(h) == name)
    }
}

/// An answer before it meets its transport: HTTP status and JSON body, if any.
struct Reply {
    status: u16,
    body: Value,
}

impl Reply {
    fn empty(status: u16) -> Reply {
        Reply {
            status,
            body: Value::Null,
        }
    }

    fn ok(body: Value) -> Reply {
        Reply { status: 200, body }
    }

    fn error(id: Value, code: i64, message: &str) -> Reply {
        let status = match code {
            METHOD_NOT_FOUND => 404,
            HEADER_MISMATCH | UNSUPPORTED_VERSION => 400,
            _ => 200,
        };
        let body = json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": code, "message": message},
        });
        Reply { status, body }
    }

    /// The JSON body, `None` when the answer has none.
    fn message(reply: Reply) -> Option<Value> {
        (!reply.body.is_null()).then_some(reply.body)
    }
}

/// `-32022` with the versions the server speaks.
fn unsupported(id: Value) -> Reply {
    let mut reply = Reply::error(id, UNSUPPORTED_VERSION, "Unsupported protocol version");
    reply.body["error"]["data"] = json!({"supported": SUPPORTED_VERSIONS});
    reply
}

fn http(reply: Reply, client: Option<String>) -> HttpOut {
    let status = reply.status;
    let body = Reply::message(reply)
        .map(|body| body.to_string().into_bytes())
        .unwrap_or_default();
    HttpOut {
        status,
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body,
        client,
    }
}

/// The `id` of a request body, `null` when it has none.
fn id_of(value: &Value) -> Value {
    value
        .get("id")
        .filter(|id| id.is_string() || id.is_number())
        .cloned()
        .unwrap_or(Value::Null)
}

fn client_name(params: &Value) -> Option<String> {
    params["_meta"][CLIENT_INFO_KEY]["name"]
        .as_str()
        .map(str::to_owned)
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Writes `message` as one line and flushes it.
async fn write_line<W: AsyncWrite + Unpin>(writer: &mut W, message: &Value) -> std::io::Result<()> {
    let mut line = message.to_string().into_bytes();
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await
}

#[cfg(test)]
mod tests;
