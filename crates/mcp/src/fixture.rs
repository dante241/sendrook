//! Local MCP servers for tests: [`http`] serves Streamable HTTP on `std::net`,
//! [`stdio_script`] is the Node stdio server `fixtures/files-mcp.mjs`.
//!
//! HTTP paths: `POST /mcp` modern era (`search_files` and `slow` answer with
//! `text/event-stream`, the rest with `application/json`), `GET /mcp` → 405;
//! `POST /legacy` legacy era with session `s-1` (a missing or wrong
//! `Mcp-Session-Id` → 400, `tools/list` answers over SSE with a `ping` `"h1"`
//! before the result); `POST /legacy-expire` answers 404 to the first request
//! after `initialize`, the next `initialize` hands out `s-2`;
//! `POST /legacy-expire-notify` answers 404 to the first notification after
//! `initialize`; `POST /legacy-ping-400` answers 400 to the client's answer of a
//! `ping`, and its first `tools/list` sends the result 300 ms after the `ping`;
//! `DELETE /legacy*` → 204; `POST /mcp-401` → 401. On `/mcp`, tool `slow_json` answers
//! with `application/json` after 5 s (at once with nothing once cancelled) and tool
//! `huge` answers 17 MiB of JSON, `big` 3 MiB; `POST /mcp-empty-pages` is `/mcp`
//! whose `tools/list` gives empty pages with a new `nextCursor` forever.

use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const MODERN_VERSION: &str = "2026-07-28";
const LEGACY_VERSION: &str = "2025-11-25";
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const SLOW_FOR: Duration = Duration::from_secs(5);
const SLOW_TICK: Duration = Duration::from_millis(200);
/// Text of the `huge` tool's answer: above the client's 16 MiB message limit.
const HUGE_BYTES: usize = 17 * 1024 * 1024;
/// Text of the `big` tool: above the 2 MiB a call result may push over IPC.
const BIG_BYTES: usize = 3 * 1024 * 1024;
/// Wait between the `ping` and the result of a `/legacy-ping-400` list.
const PING_GAP: Duration = Duration::from_millis(300);

/// Path of the Node stdio server `files-mcp.mjs`.
pub fn stdio_script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/files-mcp.mjs")
}

/// One HTTP request as the server received it.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedHttp {
    pub method: String,
    pub path: String,
    /// Request headers in arrival order; names are lowercase.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl RecordedHttp {
    /// First value of header `name` (any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// An in-process Streamable HTTP MCP server for tests.
pub struct HttpFixture {
    /// `http://127.0.0.1:<port>`, without a path.
    pub base_url: String,
    addr: SocketAddr,
    shared: Arc<Shared>,
}

impl HttpFixture {
    /// Every request received, in order.
    pub fn requests(&self) -> Vec<RecordedHttp> {
        self.shared.requests.lock().expect("requests lock").clone()
    }
}

impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees `stopped`.
        let _ = TcpStream::connect(self.addr);
    }
}

/// Starts the server on `127.0.0.1` with a free port; it stops when the `HttpFixture` drops.
pub fn http() -> HttpFixture {
    let listener = TcpListener::bind("127.0.0.1:0").expect("fixture bind");
    let addr = listener.local_addr().expect("fixture addr");
    let shared = Arc::new(Shared::default());
    let server = Arc::clone(&shared);
    thread::spawn(move || {
        for stream in listener.incoming() {
            if server.stopped.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let server = Arc::clone(&server);
            thread::spawn(move || serve(&server, stream));
        }
    });
    HttpFixture {
        base_url: format!("http://{addr}"),
        addr,
        shared,
    }
}

#[derive(Default)]
struct Shared {
    stopped: AtomicBool,
    requests: Mutex<Vec<RecordedHttp>>,
    legacy: Mutex<Sessions>,
    legacy_expire: Mutex<Sessions>,
    legacy_expire_notify: Mutex<Sessions>,
    legacy_ping_400: Mutex<Sessions>,
    /// Ids (as JSON) of `slow` calls the client cancelled.
    cancelled: Mutex<HashSet<String>>,
}

#[derive(Default)]
struct Sessions {
    issued: u32,
    current: Option<String>,
    expired: Vec<String>,
}

struct Response {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
}

enum Body {
    Empty,
    Json(Value),
    /// Complete SSE stream, one `message` event per value.
    Events(Vec<Value>),
    /// `slow` over SSE: progress every 200 ms until done or cancelled.
    Slow {
        id: Value,
        token: Option<Value>,
    },
    /// `slow_json`: one JSON answer after 5 s, nothing once cancelled.
    SlowJson {
        id: Value,
    },
    /// An SSE stream whose events go out [`PING_GAP`] apart.
    Spaced(Vec<Value>),
}

impl Response {
    fn status(status: u16) -> Self {
        Response {
            status,
            headers: Vec::new(),
            body: Body::Empty,
        }
    }

    fn json(value: Value) -> Self {
        Response {
            status: 200,
            headers: Vec::new(),
            body: Body::Json(value),
        }
    }
}

fn serve(shared: &Shared, stream: TcpStream) {
    let mut writer = stream.try_clone().expect("fixture stream clone");
    let mut reader = BufReader::new(stream);
    while let Some(request) = read_request(&mut reader) {
        shared
            .requests
            .lock()
            .expect("requests lock")
            .push(request.clone());
        let response = route(shared, &request);
        if !write_response(shared, &mut writer, response) {
            close(&writer, reader);
            return;
        }
    }
}

/// Ends a connection with a FIN rather than a reset: the write half is shut, then what
/// the client still sends is read to its end. Windows resets a socket closed with bytes
/// (or the client's FIN) unread, and a reset can drop the response the client has not
/// read yet.
fn close(writer: &TcpStream, mut reader: BufReader<TcpStream>) {
    let _ = writer.shutdown(std::net::Shutdown::Write);
    let _ = reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(1)));
    let _ = io::copy(&mut reader, &mut io::sink());
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<RecordedHttp> {
    let mut line = String::new();
    reader.read_line(&mut line).ok().filter(|read| *read > 0)?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).ok().filter(|read| *read > 0)?;
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(RecordedHttp {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Writes `response`; `false` when the connection must close.
fn write_response(shared: &Shared, stream: &mut TcpStream, response: Response) -> bool {
    let reason = match response.status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Status",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", response.status);
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    let (content_type, body) = match response.body {
        Body::Empty => (None, String::new()),
        Body::Json(value) => (Some("application/json"), value.to_string()),
        Body::Events(events) => (
            Some("text/event-stream"),
            events.iter().map(event).collect(),
        ),
        Body::Slow { id, token } => {
            // Streamed until done: no length, the connection closes after.
            head.push_str("content-type: text/event-stream\r\nconnection: close\r\n\r\n");
            if stream.write_all(head.as_bytes()).is_ok() {
                stream_slow(shared, stream, id, token);
            }
            return false;
        }
        Body::SlowJson { id } => {
            if !wait_slow(shared, &id) {
                return false;
            }
            (
                Some("application/json"),
                reply(&id, text("done", false)).to_string(),
            )
        }
        Body::Spaced(events) => {
            head.push_str("content-type: text/event-stream\r\nconnection: close\r\n\r\n");
            let mut out = stream.write_all(head.as_bytes());
            for (i, value) in events.iter().enumerate() {
                if i > 0 {
                    thread::sleep(PING_GAP);
                }
                out = out.and_then(|()| stream.write_all(event(value).as_bytes()));
            }
            let _ = out;
            return false;
        }
    };
    if let Some(content_type) = content_type {
        head.push_str(&format!("content-type: {content_type}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\n\r\n{body}", body.len()));
    stream.write_all(head.as_bytes()).is_ok()
}

fn event(value: &Value) -> String {
    format!("event: message\ndata: {value}\n\n")
}

/// Waits [`SLOW_FOR`] for call `id`; `false` once the client cancelled it.
fn wait_slow(shared: &Shared, id: &Value) -> bool {
    let key = id.to_string();
    let started = Instant::now();
    while started.elapsed() < SLOW_FOR {
        thread::sleep(SLOW_TICK);
        if shared
            .cancelled
            .lock()
            .expect("cancelled lock")
            .remove(&key)
        {
            return false;
        }
    }
    true
}

fn stream_slow(shared: &Shared, stream: &mut TcpStream, id: Value, token: Option<Value>) {
    let key = id.to_string();
    let started = Instant::now();
    let mut progress = 0;
    while started.elapsed() < SLOW_FOR {
        thread::sleep(SLOW_TICK);
        if shared
            .cancelled
            .lock()
            .expect("cancelled lock")
            .remove(&key)
        {
            return;
        }
        progress += 1;
        if let Some(token) = &token {
            let note = notification(
                "notifications/progress",
                json!({"progressToken": token, "progress": progress, "total": 25}),
            );
            if stream.write_all(event(&note).as_bytes()).is_err() {
                return;
            }
        }
    }
    let _ = stream.write_all(event(&reply(&id, text("done", false))).as_bytes());
}

fn route(shared: &Shared, request: &RecordedHttp) -> Response {
    let path = request.path.as_str();
    match (request.method.as_str(), path) {
        ("POST", "/mcp-401") => Response::status(401),
        ("POST", "/mcp" | "/mcp-empty-pages") => modern(shared, request),
        ("POST", "/legacy") => legacy(&shared.legacy, request, Variant::Plain),
        ("POST", "/legacy-expire") => legacy(&shared.legacy_expire, request, Variant::Expire),
        ("POST", "/legacy-expire-notify") => legacy(
            &shared.legacy_expire_notify,
            request,
            Variant::ExpireOnNotification,
        ),
        ("POST", "/legacy-ping-400") => {
            legacy(&shared.legacy_ping_400, request, Variant::PingAnswer400)
        }
        ("DELETE", _) if path.starts_with("/legacy") => Response::status(204),
        (_, "/mcp" | "/legacy" | "/legacy-expire") => Response::status(405),
        _ => Response::status(404),
    }
}

fn modern(shared: &Shared, request: &RecordedHttp) -> Response {
    let Ok(message) = serde_json::from_str::<Value>(&request.body) else {
        return Response::json(failure(&Value::Null, -32700, "Parse error"));
    };
    let (Some(id), Some(method)) = (message.get("id"), message["method"].as_str()) else {
        if message["method"] == "notifications/cancelled" {
            let key = message["params"]["requestId"].to_string();
            shared.cancelled.lock().expect("cancelled lock").insert(key);
        }
        return Response::status(202);
    };
    let params = &message["params"];
    if params["_meta"][VERSION_KEY].is_null() {
        return Response::json(failure(id, -32022, "Missing protocol version"));
    }
    let token = params["_meta"].get("progressToken").cloned();
    if request.path == "/mcp-empty-pages" && method == "tools/list" {
        // A new cursor on every page: only a page cap ends the list.
        let next = format!("{}x", params["cursor"].as_str().unwrap_or_default());
        return Response::json(reply(id, json!({"tools": [], "nextCursor": next})));
    }
    if method == "tools/call" {
        match params["name"].as_str() {
            Some("slow_json") => {
                return Response {
                    status: 200,
                    headers: Vec::new(),
                    body: Body::SlowJson { id: id.clone() },
                };
            }
            Some("big") => {
                let big = "x".repeat(BIG_BYTES);
                return Response::json(reply(id, text(&big, false)));
            }
            Some("huge") => {
                let huge = "x".repeat(HUGE_BYTES);
                return Response::json(reply(id, text(&huge, false)));
            }
            Some("slow") => {
                let body = Body::Slow {
                    id: id.clone(),
                    token,
                };
                return Response {
                    status: 200,
                    headers: Vec::new(),
                    body,
                };
            }
            Some("search_files") => {
                let token = token.unwrap_or_else(|| id.clone());
                let progress = notification(
                    "notifications/progress",
                    json!({"progressToken": token, "progress": 1, "total": 1}),
                );
                let body = Body::Events(vec![progress, answer(Era::Modern, id, method, params)]);
                return Response {
                    status: 200,
                    headers: Vec::new(),
                    body,
                };
            }
            _ => {}
        }
    }
    Response::json(answer(Era::Modern, id, method, params))
}

/// How a legacy path departs from `/legacy`.
#[derive(Clone, Copy, PartialEq)]
enum Variant {
    Plain,
    /// The first request after `initialize` finds the session expired.
    Expire,
    /// The first notification after `initialize` finds the session expired.
    ExpireOnNotification,
    /// Answers to the server's `ping` get 400; the first list spaces its events.
    PingAnswer400,
}

fn legacy(sessions: &Mutex<Sessions>, request: &RecordedHttp, variant: Variant) -> Response {
    let Ok(message) = serde_json::from_str::<Value>(&request.body) else {
        return Response::status(400);
    };
    let mut sessions = sessions.lock().expect("sessions lock");
    let method = message["method"].as_str();
    if method == Some("initialize") {
        sessions.issued += 1;
        let session = format!("s-{}", sessions.issued);
        sessions.current = Some(session.clone());
        let mut response = Response::json(answer(
            Era::Legacy,
            &message["id"],
            "initialize",
            &message["params"],
        ));
        response.headers.push(("mcp-session-id", session));
        return response;
    }
    let session = request.header("mcp-session-id");
    if session.is_some_and(|session| sessions.expired.iter().any(|old| old == session)) {
        return Response::status(404);
    }
    if session.is_none() || session != sessions.current.as_deref() {
        return Response::status(400);
    }
    let (Some(id), Some(method)) = (message.get("id"), method) else {
        // A notification or an answer to our `ping`.
        if variant == Variant::PingAnswer400 && message.get("id").is_some() {
            return Response::status(400);
        }
        if variant == Variant::ExpireOnNotification && sessions.issued == 1 {
            let old = sessions.current.take().expect("current session");
            sessions.expired.push(old);
            return Response::status(404);
        }
        return Response::status(202);
    };
    if variant == Variant::Expire && sessions.issued == 1 {
        let old = sessions.current.take().expect("current session");
        sessions.expired.push(old);
        return Response::status(404);
    }
    let result = answer(Era::Legacy, id, method, &message["params"]);
    if method == "tools/list" && message["params"]["cursor"].is_null() {
        let ping = json!({"jsonrpc": "2.0", "id": "h1", "method": "ping"});
        let body = match variant {
            Variant::PingAnswer400 => Body::Spaced(vec![ping, result]),
            _ => Body::Events(vec![ping, result]),
        };
        return Response {
            status: 200,
            headers: Vec::new(),
            body,
        };
    }
    Response::json(result)
}

#[derive(Clone, Copy, PartialEq)]
enum Era {
    Modern,
    Legacy,
}

/// The JSON-RPC answer to request `id`, as `files-mcp.mjs` gives it.
fn answer(era: Era, id: &Value, method: &str, params: &Value) -> Value {
    let server_info = json!({"name": "files-mcp", "version": "1.0.0"});
    let capabilities = json!({"tools": {}, "resources": {}, "prompts": {}});
    let result = match method {
        "server/discover" if era == Era::Modern => Ok(json!({
            "supportedVersions": [MODERN_VERSION],
            "serverInfo": server_info,
            "capabilities": capabilities,
        })),
        "initialize" if era == Era::Legacy => Ok(json!({
            "protocolVersion": LEGACY_VERSION,
            "serverInfo": server_info,
            "capabilities": capabilities,
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools(params["cursor"].as_str())),
        "tools/call" => call_tool(era, params),
        "resources/list" => Ok(json!({"resources": [
            {"uri": "file:///fixtures/readme.md", "name": "readme.md", "mimeType": "text/markdown"},
            {"uri": "file:///fixtures/dev.env.yaml", "name": "dev.env.yaml", "mimeType": "application/yaml"},
            {"uri": "file:///fixtures/logo.png", "name": "logo.png", "mimeType": "image/png"},
        ]})),
        "resources/read" => read_resource(params["uri"].as_str().unwrap_or_default()),
        "prompts/list" => Ok(json!({"prompts": [
            {"name": "summarize", "description": "Summarize a topic",
             "arguments": [{"name": "topic", "description": "What to summarize", "required": true}]},
            {"name": "review", "description": "Review a file",
             "arguments": [{"name": "file", "description": "File to review", "required": false}]},
        ]})),
        "prompts/get" => get_prompt(
            params["name"].as_str().unwrap_or_default(),
            &params["arguments"],
        ),
        _ => Err((-32601, "Method not found")),
    };
    match result {
        Ok(result) => reply(id, result),
        Err((code, message)) => failure(id, code, message),
    }
}

fn tools(cursor: Option<&str>) -> Value {
    let object = |properties: Value, required: Value| json!({"type": "object", "properties": properties, "required": required});
    match cursor {
        Some("p2") => json!({"tools": [
            {"name": "echo_env", "description": "Value of an environment variable",
             "inputSchema": object(json!({"name": {"type": "string"}}), json!(["name"]))},
            {"name": "slow", "description": "Reports progress for 5 seconds",
             "inputSchema": object(json!({}), json!([]))},
        ]}),
        _ => json!({"tools": [
            {"name": "read_file", "description": "Read a workspace file",
             "inputSchema": object(json!({"path": {"type": "string"}}), json!(["path"])),
             "annotations": {"readOnlyHint": true}},
            {"name": "search_files", "description": "Find files by glob pattern",
             "inputSchema": object(
                 json!({"pattern": {"type": "string"}, "contains": {"type": "string"},
                        "limit": {"type": "integer", "default": 20}}),
                 json!(["pattern"]))},
            {"name": "write_file", "description": "Write a workspace file",
             "inputSchema": object(json!({"path": {"type": "string"}, "content": {"type": "string"}}),
                                   json!(["path", "content"])),
             "annotations": {"destructiveHint": true}},
            {"name": "list_dir", "description": "List a directory",
             "inputSchema": object(json!({"path": {"type": "string"}}), json!([]))},
        ], "nextCursor": "p2"}),
    }
}

fn call_tool(era: Era, params: &Value) -> Result<Value, (i64, &'static str)> {
    let input = &params["arguments"];
    let string = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
    match params["name"].as_str().unwrap_or_default() {
        "read_file" => Ok(text(&format!("contents of {}", string("path")), false)),
        "search_files" if string("pattern").is_empty() => Ok(text("pattern is empty", true)),
        "search_files" => Ok(text(
            "environments/dev.env.yaml\nenvironments/prod.env.yaml",
            false,
        )),
        "write_file" if era == Era::Modern => Ok(json!({
            "resultType": "input_required",
            "inputRequests": {"confirm": {"method": "elicitation/create"}},
        })),
        "write_file" => Ok(text(&format!("wrote {}", string("path")), false)),
        "list_dir" => Ok(text("collections/\nenvironments/\nprotos/", false)),
        "echo_env" => {
            let value = std::env::var(string("name")).unwrap_or_else(|_| "<unset>".to_owned());
            Ok(text(&value, false))
        }
        _ => Err((-32602, "Unknown tool")),
    }
}

fn read_resource(uri: &str) -> Result<Value, (i64, &'static str)> {
    let contents = match uri {
        "file:///fixtures/readme.md" => {
            json!({"uri": uri, "mimeType": "text/markdown", "text": "# Fixtures\n"})
        }
        "file:///fixtures/dev.env.yaml" => {
            json!({"uri": uri, "mimeType": "application/yaml", "text": "name: dev\n"})
        }
        // The 8-byte PNG signature.
        "file:///fixtures/logo.png" => {
            json!({"uri": uri, "mimeType": "image/png", "blob": "iVBORw0KGgo="})
        }
        _ => return Err((-32002, "Resource not found")),
    };
    Ok(json!({"contents": [contents]}))
}

fn get_prompt(name: &str, input: &Value) -> Result<Value, (i64, &'static str)> {
    let message = |description: &str, text: String| {
        json!({"description": description,
               "messages": [{"role": "user", "content": {"type": "text", "text": text}}]})
    };
    match name {
        "summarize" => match input["topic"].as_str().filter(|topic| !topic.is_empty()) {
            Some(topic) => Ok(message("Summarize a topic", format!("Summarize {topic}"))),
            None => Err((-32602, "Missing required argument topic")),
        },
        "review" => {
            let file = input["file"].as_str().unwrap_or("the changes");
            Ok(message("Review a file", format!("Review {file}")))
        }
        _ => Err((-32602, "Unknown prompt")),
    }
}

fn text(value: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": value}], "isError": is_error})
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

#[cfg(test)]
#[path = "fixture/tests.rs"]
mod tests;
