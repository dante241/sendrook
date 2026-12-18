//! The MCP client: handshake, list and call.
//!
//! Every JSON-RPC line sent or received is logged as a [`LogLine`]; a warning is
//! logged as `dir: Info`, `kind: Rpc`, `rpc: None` with `raw` =
//! `{"warning": <code>, "args": {..}}`.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_http::HttpError;
use sendrook_model::{
    McpCallKind, McpCallResult, McpEntry, McpEra, McpServerInfo, MessageDir, MessageKind, RpcInfo,
};
use serde_json::{Map, Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::error::McpError;
use crate::transport::{Incoming, Transport};

/// The protocol version of the modern era (`server/discover`).
pub const MODERN_VERSION: &str = "2026-07-28";
/// The version a legacy `initialize` asks for.
pub const LEGACY_VERSION: &str = "2025-11-25";
/// Versions a legacy `initialize` may answer with.
pub const LEGACY_ACCEPTED: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// How long `server/discover` may stay unanswered before falling back to legacy.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// Most entries one `list` returns, and most pages it asks for.
pub const LIST_CAP: usize = 1000;

/// The `_meta` key carrying the protocol version of a modern-era message.
pub const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
pub(crate) const CLIENT_INFO_KEY: &str = "io.modelcontextprotocol/clientInfo";
pub(crate) const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
/// Stderr kept for `mcp.server_exited`.
const STDERR_TAIL: usize = 4 * 1024;

/// Who the client says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

/// One line of the session log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub dir: MessageDir,
    pub raw: String,
    pub rpc: Option<RpcInfo>,
    /// `Rpc` or `Stderr`.
    pub kind: MessageKind,
}

type Reply = Result<Value, McpError>;

struct Pending {
    started: Instant,
    reply: oneshot::Sender<Reply>,
}

/// To the task that owns the transport.
enum Out {
    Send(Value, Option<oneshot::Sender<Result<(), McpError>>>),
    Protocol(McpEra, String),
    Close(oneshot::Sender<()>),
}

#[derive(Default)]
struct State {
    pending: HashMap<u64, Pending>,
    /// Set once the server is gone.
    exited: Option<Option<i32>>,
    stderr: String,
    /// How many times the server dropped the HTTP session.
    expiries: u64,
    /// Set by [`Client::close`]: requests still waiting then are cancelled.
    closed: bool,
}

impl State {
    fn exited_error(&self) -> Option<McpError> {
        self.exited.map(|code| McpError::ServerExited {
            code,
            stderr: self.stderr.clone(),
        })
    }
}

/// A connected MCP session; shared as `Arc<Client>`, so every call takes `&self`.
pub struct Client {
    state: Arc<Mutex<State>>,
    out: mpsc::UnboundedSender<Out>,
    log: mpsc::Sender<LogLine>,
    next_id: AtomicU64,
    /// `_meta` of every modern request.
    meta: Option<Value>,
    /// `initialize` params of a legacy session, sent again when the session expires.
    init: Option<Value>,
    /// Session expiries already answered by a new `initialize`.
    reinit: tokio::sync::Mutex<u64>,
    timeout: Duration,
    tasks: [JoinHandle<()>; 2],
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("meta", &self.meta)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

impl Client {
    /// Probes the modern era with `server/discover`; any JSON-RPC error, HTTP 400/404/405
    /// or silence for [`PROBE_TIMEOUT`] falls back to legacy `initialize`. `timeout`
    /// bounds every later request.
    pub async fn connect<T: Transport + 'static>(
        transport: T,
        incoming: mpsc::Receiver<Incoming>,
        info: ClientInfo,
        log: mpsc::Sender<LogLine>,
        timeout: Duration,
    ) -> Result<(Client, McpServerInfo), McpError> {
        let state = Arc::new(Mutex::new(State::default()));
        let (out, out_rx) = mpsc::unbounded_channel();
        let writer = tokio::spawn(write_loop(transport, out_rx, log.clone()));
        let reader = tokio::spawn(read_loop(
            incoming,
            Arc::clone(&state),
            out.clone(),
            log.clone(),
        ));
        let client_info = json!({"name": info.name, "version": info.version});
        let mut client = Client {
            state,
            out,
            log,
            // The probe takes id 0, so `initialize` (legacy) or the first request after
            // `server/discover` (modern) is id 1.
            next_id: AtomicU64::new(0),
            meta: Some(json!({
                VERSION_KEY: MODERN_VERSION,
                CLIENT_INFO_KEY: client_info.clone(),
                CAPABILITIES_KEY: {},
            })),
            init: None,
            reinit: tokio::sync::Mutex::new(0),
            timeout,
            tasks: [writer, reader],
        };

        let probe = client
            .request(
                "server/discover",
                json!({}),
                PROBE_TIMEOUT,
                false,
                &CancellationToken::new(),
            )
            .await;
        let modern = match probe {
            Ok(result) => {
                let versions = result["supportedVersions"].as_array();
                versions
                    .is_some_and(|v| v.iter().any(|v| v == MODERN_VERSION))
                    .then_some(result)
            }
            Err(McpError::RpcError { .. } | McpError::Timeout { .. }) => None,
            Err(McpError::HttpStatus {
                status: 400 | 404 | 405,
            }) => None,
            Err(e) => return Err(e),
        };
        let (era, version, result) = match modern {
            Some(result) => (McpEra::Modern, MODERN_VERSION.to_owned(), result),
            None => {
                client.meta = None;
                let params = json!({
                    "protocolVersion": LEGACY_VERSION,
                    "capabilities": {},
                    "clientInfo": client_info,
                });
                let result = client
                    .request(
                        "initialize",
                        params.clone(),
                        timeout,
                        false,
                        &CancellationToken::new(),
                    )
                    .await?;
                let version = result["protocolVersion"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                if !LEGACY_ACCEPTED.contains(&version.as_str()) {
                    return Err(McpError::VersionUnsupported { version });
                }
                let _ = client
                    .out
                    .send(Out::Protocol(McpEra::Legacy, version.clone()));
                client
                    .notify("notifications/initialized", Value::Null)
                    .await?;
                client.init = Some(params);
                (McpEra::Legacy, version, result)
            }
        };
        if era == McpEra::Modern {
            let _ = client.out.send(Out::Protocol(era, version.clone()));
        }
        let has = |key: &str| {
            result["capabilities"]
                .get(key)
                .is_some_and(|v| !v.is_null())
        };
        let server = McpServerInfo {
            era,
            protocol_version: version,
            name: text(&result["serverInfo"]["name"]),
            version: text(&result["serverInfo"]["version"]),
            tools: has("tools"),
            resources: has("resources"),
            prompts: has("prompts"),
            instructions: result["instructions"].as_str().map(str::to_owned),
        };
        Ok((client, server))
    }

    /// The tools, resources or prompts of the server, every page up to [`LIST_CAP`]
    /// entries or pages; a list cut short, or a cursor given twice, warns
    /// `mcp.list_truncated`.
    pub async fn list(&self, kind: McpCallKind) -> Result<Vec<McpEntry>, McpError> {
        let (method, key, warn_kind) = match kind {
            McpCallKind::Tool => ("tools/list", "tools", "tool"),
            McpCallKind::Resource => ("resources/list", "resources", "resource"),
            McpCallKind::Prompt => ("prompts/list", "prompts", "prompt"),
        };
        let mut entries = Vec::new();
        let mut cursor: Option<String> = None;
        let mut cursors = HashSet::new();
        for _ in 0..LIST_CAP {
            let params = match &cursor {
                Some(cursor) => json!({"cursor": cursor}),
                None => json!({}),
            };
            let page = self
                .request(
                    method,
                    params,
                    self.timeout,
                    false,
                    &CancellationToken::new(),
                )
                .await?;
            if let Some(items) = page[key].as_array() {
                entries.extend(items.iter().map(|item| entry(kind, item)));
            }
            cursor = page["nextCursor"].as_str().map(str::to_owned);
            if entries.len() >= LIST_CAP {
                if entries.len() > LIST_CAP || cursor.is_some() {
                    entries.truncate(LIST_CAP);
                    self.warn("mcp.list_truncated", json!({"kind": warn_kind}))
                        .await;
                }
                break;
            }
            match &cursor {
                None => return Ok(entries),
                Some(next) if !cursors.insert(next.clone()) => break,
                Some(_) => {}
            }
        }
        if cursor.is_some() && entries.len() < LIST_CAP {
            self.warn("mcp.list_truncated", json!({"kind": warn_kind}))
                .await;
        }
        Ok(entries)
    }

    /// Calls tool, reads resource or gets prompt `name`; `arguments` must be an object.
    pub async fn call(
        &self,
        kind: McpCallKind,
        name: &str,
        arguments: Option<serde_json::Value>,
        cancel: CancellationToken,
    ) -> Result<McpCallResult, McpError> {
        if arguments.as_ref().is_some_and(|a| !a.is_object()) {
            return Err(McpError::ArgumentsInvalid { line: 1, column: 1 });
        }
        let arguments = arguments.unwrap_or_else(|| json!({}));
        let (method, params) = match kind {
            McpCallKind::Tool => ("tools/call", json!({"name": name, "arguments": arguments})),
            McpCallKind::Resource => ("resources/read", json!({"uri": name})),
            McpCallKind::Prompt => ("prompts/get", json!({"name": name, "arguments": arguments})),
        };
        let started = Instant::now();
        let progress = kind == McpCallKind::Tool;
        let result = self
            .request(method, params, self.timeout, progress, &cancel)
            .await?;
        let elapsed_ms = u64::try_from(started.elapsed().as_micros().div_ceil(1000))
            .unwrap_or(u64::MAX)
            .max(1);
        let input_required = result["resultType"] == "input_required";
        if input_required {
            self.warn("mcp.input_required", json!({"name": name})).await;
        }
        Ok(McpCallResult {
            result_json: serde_json::to_string_pretty(&result).unwrap_or_default(),
            is_error: result["isError"] == true,
            input_required,
            elapsed_ms,
        })
    }

    /// The last lines of the server's stderr (at most 4 KiB).
    pub fn stderr(&self) -> String {
        self.state.lock().expect("client state").stderr.clone()
    }

    /// Ends the session and its transport; requests still waiting fail with
    /// `http.cancelled`.
    pub async fn close(&self) {
        self.state.lock().expect("client state").closed = true;
        let (done, wait) = oneshot::channel();
        if self.out.send(Out::Close(done)).is_ok() {
            let _ = wait.await;
        }
    }

    /// Sends request `method` and waits for its answer. `progress` asks the server for
    /// progress notifications. When the server drops a legacy session, the client
    /// initializes once more and sends the request again, once.
    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        progress: bool,
        cancel: &CancellationToken,
    ) -> Result<Value, McpError> {
        // A session dropped while no request waited (on a notification) is renewed
        // before this one goes out.
        if self.init.is_some() {
            self.reinitialise().await?;
        }
        let (answer, expired) = self
            .request_once(method, params.clone(), timeout, progress, cancel)
            .await;
        if !expired || self.init.is_none() {
            return answer;
        }
        self.reinitialise().await?;
        self.request_once(method, params, timeout, progress, cancel)
            .await
            .0
    }

    /// `initialize` + `notifications/initialized` again, unless another request already
    /// did it for every expiry so far.
    async fn reinitialise(&self) -> Result<(), McpError> {
        let mut handled = self.reinit.lock().await;
        let expiries = self.state.lock().expect("client state").expiries;
        if *handled >= expiries {
            return Ok(());
        }
        let params = self.init.clone().unwrap_or_default();
        let cancel = CancellationToken::new();
        self.request_once("initialize", params, self.timeout, false, &cancel)
            .await
            .0?;
        self.notify("notifications/initialized", Value::Null)
            .await?;
        *handled = expiries;
        Ok(())
    }

    /// One attempt of [`Client::request`]; `true` when the session expired meanwhile.
    async fn request_once(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        progress: bool,
        cancel: &CancellationToken,
    ) -> (Result<Value, McpError>, bool) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut params = self.with_meta(params);
        if progress {
            meta_of(&mut params).insert("progressToken".to_owned(), json!(id));
        }
        let (reply, answer) = oneshot::channel();
        let seen = {
            let mut state = self.state.lock().expect("client state");
            if let Some(e) = state.exited_error() {
                return (Err(e), false);
            }
            state.pending.insert(
                id,
                Pending {
                    started: Instant::now(),
                    reply,
                },
            );
            state.expiries
        };
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if let Err(e) = self.send(message).await {
            self.forget(id);
            return (Err(e), false);
        }
        let answer = tokio::select! {
            answer = answer => match answer {
                Ok(Ok(message)) => match message.get("error") {
                    Some(error) => Err(McpError::RpcError {
                        code: error["code"].as_i64().unwrap_or_default(),
                        message: text(&error["message"]),
                    }),
                    None => Ok(message["result"].clone()),
                },
                Ok(Err(e)) => Err(e),
                Err(_) => Err(self.gone()),
            },
            () = tokio::time::sleep(timeout) => {
                self.forget(id);
                Err(McpError::Timeout { method: method.to_owned() })
            }
            () = cancel.cancelled() => {
                self.forget(id);
                let _ = self
                    .notify("notifications/cancelled", json!({"requestId": id}))
                    .await;
                Err(McpError::Http(HttpError::Cancelled))
            }
        };
        let expired = matches!(answer, Err(McpError::HttpStatus { status: 404 }))
            && self.state.lock().expect("client state").expiries > seen;
        (answer, expired)
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), McpError> {
        let mut message = json!({"jsonrpc": "2.0", "method": method});
        let params = self.with_meta(params);
        if !params.is_null() {
            message["params"] = params;
        }
        self.send(message).await
    }

    async fn send(&self, message: Value) -> Result<(), McpError> {
        let (done, sent) = oneshot::channel();
        if self.out.send(Out::Send(message, Some(done))).is_err() {
            return Err(self.gone());
        }
        sent.await.unwrap_or_else(|_| Err(self.gone()))
    }

    /// `params` with the modern `_meta` merged in (unchanged in legacy).
    fn with_meta(&self, mut params: Value) -> Value {
        if let Some(Value::Object(meta)) = &self.meta {
            if params.is_null() {
                params = json!({});
            }
            let target = meta_of(&mut params);
            for (key, value) in meta {
                target.insert(key.clone(), value.clone());
            }
        }
        params
    }

    fn forget(&self, id: u64) {
        self.state.lock().expect("client state").pending.remove(&id);
    }

    fn gone(&self) -> McpError {
        let state = self.state.lock().expect("client state");
        state.exited_error().unwrap_or(McpError::ServerExited {
            code: None,
            stderr: state.stderr.clone(),
        })
    }

    async fn warn(&self, code: &str, args: Value) {
        let raw = json!({"warning": code, "args": args}).to_string();
        let _ = self
            .log
            .send(LogLine {
                dir: MessageDir::Info,
                raw,
                rpc: None,
                kind: MessageKind::Rpc,
            })
            .await;
    }
}

/// The `_meta` object of `params`, created when missing.
fn meta_of(params: &mut Value) -> &mut Map<String, Value> {
    if !params.is_object() {
        *params = json!({});
    }
    let meta = params
        .as_object_mut()
        .expect("object")
        .entry("_meta")
        .or_insert_with(|| json!({}));
    if !meta.is_object() {
        *meta = json!({});
    }
    meta.as_object_mut().expect("object")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn opt_text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn entry(kind: McpCallKind, item: &Value) -> McpEntry {
    let schema_json = match kind {
        McpCallKind::Tool => item.get("inputSchema").map(Value::to_string),
        McpCallKind::Resource => None,
        McpCallKind::Prompt => Some(prompt_schema(&item["arguments"]).to_string()),
    };
    McpEntry {
        name: text(&item["name"]),
        title: opt_text(&item["title"]).or_else(|| opt_text(&item["annotations"]["title"])),
        description: opt_text(&item["description"]),
        schema_json,
        uri: opt_text(&item["uri"]),
        mime_type: opt_text(&item["mimeType"]),
        destructive: item["annotations"]["destructiveHint"] == true,
        read_only: item["annotations"]["readOnlyHint"] == true,
    }
}

/// JSON Schema object of a prompt's `arguments`.
fn prompt_schema(arguments: &Value) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for argument in arguments.as_array().into_iter().flatten() {
        let name = text(&argument["name"]);
        let mut property = json!({"type": "string"});
        if let Some(description) = argument["description"].as_str() {
            property["description"] = json!(description);
        }
        if argument["required"] == true {
            required.push(json!(name));
        }
        properties.insert(name, property);
    }
    json!({"type": "object", "properties": properties, "required": required})
}

fn rpc_info(message: &Value) -> RpcInfo {
    RpcInfo {
        method: opt_text(&message["method"]),
        id: id_text(&message["id"]),
        elapsed_ms: None,
        error_code: message["error"]["code"].as_i64(),
    }
}

fn id_text(id: &Value) -> Option<String> {
    match id {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// Owns the transport: sends in order, logging each line before it goes out.
async fn write_loop<T: Transport>(
    mut transport: T,
    mut out: mpsc::UnboundedReceiver<Out>,
    log: mpsc::Sender<LogLine>,
) {
    while let Some(next) = out.recv().await {
        match next {
            Out::Send(message, done) => {
                let line = LogLine {
                    dir: MessageDir::Sent,
                    raw: message.to_string(),
                    rpc: Some(rpc_info(&message)),
                    kind: MessageKind::Rpc,
                };
                let _ = log.send(line).await;
                let sent = transport.send(message).await;
                if let Some(done) = done {
                    let _ = done.send(sent);
                }
            }
            Out::Protocol(era, version) => transport.set_protocol(era, &version),
            Out::Close(done) => {
                transport.close().await;
                let _ = done.send(());
                return;
            }
        }
    }
}

/// Logs what arrives, answers server requests and hands answers to their caller.
async fn read_loop(
    mut incoming: mpsc::Receiver<Incoming>,
    state: Arc<Mutex<State>>,
    out: mpsc::UnboundedSender<Out>,
    log: mpsc::Sender<LogLine>,
) {
    while let Some(next) = incoming.recv().await {
        match next {
            Incoming::Message { value, raw } => {
                let has_method = value.get("method").is_some();
                let pending = match value["id"].as_u64() {
                    Some(id) if !has_method => {
                        state.lock().expect("client state").pending.remove(&id)
                    }
                    _ => None,
                };
                // An answer carries no method of its own: its `rpc.method` stays empty.
                let mut rpc = rpc_info(&value);
                if let Some(pending) = &pending {
                    rpc.elapsed_ms = Some(
                        u64::try_from(pending.started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    );
                }
                let line = LogLine {
                    dir: MessageDir::Received,
                    raw,
                    rpc: Some(rpc),
                    kind: MessageKind::Rpc,
                };
                let _ = log.send(line).await;
                if let Some(pending) = pending {
                    let _ = pending.reply.send(Ok(value));
                } else if has_method && value.get("id").is_some_and(|id| !id.is_null()) {
                    let answer = if value["method"] == "ping" {
                        json!({"jsonrpc": "2.0", "id": value["id"], "result": {}})
                    } else {
                        json!({
                            "jsonrpc": "2.0",
                            "id": value["id"],
                            "error": {"code": -32601, "message": "Method not found"}
                        })
                    };
                    let _ = out.send(Out::Send(answer, None));
                }
            }
            Incoming::Stderr(line) => {
                {
                    let mut state = state.lock().expect("client state");
                    state.stderr.push_str(&line);
                    state.stderr.push('\n');
                    if state.stderr.len() > STDERR_TAIL {
                        let mut start = state.stderr.len() - STDERR_TAIL;
                        while !state.stderr.is_char_boundary(start) {
                            start += 1;
                        }
                        state.stderr.drain(..start);
                    }
                }
                let line = LogLine {
                    dir: MessageDir::Info,
                    raw: line,
                    rpc: None,
                    kind: MessageKind::Stderr,
                };
                let _ = log.send(line).await;
            }
            Incoming::Failed {
                id: Some(id),
                error,
            } => {
                let pending = state.lock().expect("client state").pending.remove(&id);
                if let Some(pending) = pending {
                    let _ = pending.reply.send(Err(error));
                }
            }
            Incoming::Failed { id: None, error } => {
                let mut state = state.lock().expect("client state");
                for (_, pending) in state.pending.drain() {
                    let _ = pending.reply.send(Err(again(&error)));
                }
            }
            Incoming::SessionExpired => {
                let mut state = state.lock().expect("client state");
                state.expiries += 1;
                for (_, pending) in state.pending.drain() {
                    let _ = pending
                        .reply
                        .send(Err(McpError::HttpStatus { status: 404 }));
                }
            }
            Incoming::Closed { code } => {
                let mut state = state.lock().expect("client state");
                state.exited = Some(code);
                let stderr = state.stderr.clone();
                for (_, pending) in state.pending.drain() {
                    let error = McpError::ServerExited {
                        code,
                        stderr: stderr.clone(),
                    };
                    let _ = pending.reply.send(Err(error));
                }
            }
        }
    }
    // Nothing more can arrive: requests still waiting get no answer.
    let mut state = state.lock().expect("client state");
    state.exited.get_or_insert(None);
    let closed = state.closed;
    let stderr = state.stderr.clone();
    for (_, pending) in state.pending.drain() {
        let error = match closed {
            true => McpError::Http(HttpError::Cancelled),
            false => McpError::ServerExited {
                code: None,
                stderr: stderr.clone(),
            },
        };
        let _ = pending.reply.send(Err(error));
    }
}

/// `error` once more, for the next of the requests it fails together.
fn again(error: &McpError) -> McpError {
    match error {
        McpError::MessageTooLarge { bytes, max } => McpError::MessageTooLarge {
            bytes: *bytes,
            max: *max,
        },
        McpError::HttpStatus { status } => McpError::HttpStatus { status: *status },
        other => McpError::ServerExited {
            code: None,
            stderr: other.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "client/tests.rs"]
mod tests;
