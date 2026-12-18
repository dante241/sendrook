//! Assistant test servers: a fake AI provider (Anthropic, OpenAI-compatible and
//! Ollama wires, model lists, errors, stalls, redirects), an echo server whose
//! responses the assistant is asked about, a recorder that answers 502 to anything
//! (proxy or redirect target), and a closed port.
//!
//! Every server is hyper HTTP/1.1 on `127.0.0.1` on its own thread and runtime, so a
//! test blocking its own runtime never stalls it; dropping a server stops it.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep;
use tokio_rustls::TlsAcceptor;

type Body = UnsyncBoxBody<Bytes, Infallible>;
type Reply = Pin<Box<dyn Future<Output = Response<Body>> + Send>>;
type Handler = Arc<dyn Fn(Request<Incoming>) -> Reply + Send + Sync>;

/// The wire a [`FakeProvider`] speaks on its chat and model routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FakeFormat {
    /// `POST {prefix}/v1/messages` (also the gateway kind), `GET {prefix}/v1/models`.
    #[default]
    Anthropic,
    /// `POST {prefix}/v1/chat/completions`, `GET {prefix}/v1/models`.
    OpenAi,
    /// `POST {prefix}/api/chat`, `GET {prefix}/api/tags`.
    Ollama,
}

/// Where a chat reply pauses, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stall {
    #[default]
    None,
    /// Before the response head.
    BeforeHead(u64),
    /// After the first delta.
    MidStream(u64),
    /// Before every delta.
    Drip(u64),
}

/// One scripted chat reply of a [`FakeProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeReply {
    /// Text pieces, one event (or NDJSON line) each.
    Text(Vec<String>),
    /// Optional text, then tool calls `(id, name, JSON args)` in order.
    Tools {
        text: String,
        calls: Vec<(String, String, String)>,
    },
}

/// What a [`FakeProvider`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeScript {
    pub format: FakeFormat,
    /// One per chat request, in order; once empty, chat replies stream `deltas`.
    pub replies: VecDeque<FakeReply>,
    /// Path prefix of every route (part of [`FakeProvider::base_url`]).
    pub prefix: String,
    /// Text pieces of the chat reply, one event (or NDJSON line) each.
    pub deltas: Vec<String>,
    /// Chat status; other than 200 answers `error_body` instead of a stream.
    pub status: u16,
    /// `retry-after` of a non-200 chat answer.
    pub retry_after: Option<u64>,
    pub error_body: Option<String>,
    /// An error event after the first delta ends the stream.
    pub error_mid_stream: bool,
    pub stall: Stall,
    /// Every request gets `302` with this `Location`.
    pub redirect_to: Option<String>,
    /// Names of the model route.
    pub models: Vec<String>,
    pub models_status: u16,
    /// Replaces the whole body of the model route.
    pub models_body: Option<String>,
}

impl Default for FakeScript {
    fn default() -> Self {
        Self {
            format: FakeFormat::Anthropic,
            replies: VecDeque::new(),
            prefix: String::new(),
            deltas: vec!["Hel".into(), "lo".into()],
            status: 200,
            retry_after: None,
            error_body: None,
            error_mid_stream: false,
            stall: Stall::None,
            redirect_to: None,
            models: vec!["m-a".into(), "m-b".into()],
            models_status: 200,
            models_body: None,
        }
    }
}

/// One request a server received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub method: String,
    /// Path and query.
    pub path: String,
    /// Lowercase names, in the order received.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A fake AI provider; dropping it stops it.
pub struct FakeProvider {
    base: String,
    captured: Arc<Mutex<Vec<Captured>>>,
    _server: Served,
}

impl FakeProvider {
    pub async fn start(script: FakeScript) -> FakeProvider {
        Self::serve(script, None).await
    }

    /// The same server over TLS with a self-signed certificate for `localhost`.
    pub async fn start_tls(script: FakeScript) -> FakeProvider {
        let (_, acceptor) = super::tls_acceptor();
        Self::serve(script, Some(acceptor)).await
    }

    async fn serve(script: FakeScript, acceptor: Option<TlsAcceptor>) -> FakeProvider {
        let tls = acceptor.is_some();
        let captured = Arc::new(Mutex::new(Vec::new()));
        let replies = Arc::new(Mutex::new(script.replies.clone()));
        let script = Arc::new(script);
        let record = Arc::clone(&captured);
        let prefix = script.prefix.clone();
        let handler: Handler = Arc::new(move |req| {
            let script = Arc::clone(&script);
            let record = Arc::clone(&record);
            let replies = Arc::clone(&replies);
            Box::pin(async move {
                let captured = capture(req).await;
                record.lock().unwrap().push(captured.clone());
                provider_reply(&script, &captured, &replies).await
            })
        });
        let server = Served::start("ai-fake-provider", acceptor, handler).await;
        let scheme = if tls { "https" } else { "http" };
        FakeProvider {
            base: format!("{scheme}://127.0.0.1:{}{prefix}", server.addr.port()),
            captured,
            _server: server,
        }
    }

    /// `http(s)://127.0.0.1:<port>` + the script's prefix.
    pub fn base_url(&self) -> String {
        self.base.clone()
    }

    /// Every request received so far.
    pub fn requests(&self) -> Vec<Captured> {
        self.captured.lock().unwrap().clone()
    }
}

/// Body of the `/post` route of [`EchoServer`].
const ECHO_POST: &str = r#"{"json":{"name":"Sendrook","email":"team@example.com","roles":["admin"]},"token":"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl"}"#;
const ECHO_UUID: &str = r#"{"uuid":"0f9e8d7c-0000-4000-8000-000000000001"}"#;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The server the assistant's questions are about: `POST /post`, `GET /uuid`,
/// `/big` (40 960 bytes of JSON), `/small` (1 024), `/png` (2 000), `/fail` (500), and
/// `POST /echo` reflecting the request it received as JSON.
pub struct EchoServer {
    hits: Arc<AtomicUsize>,
    server: Served,
}

impl EchoServer {
    pub async fn start() -> EchoServer {
        let hits = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&hits);
        let handler: Handler = Arc::new(move |req| {
            count.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                let captured = capture(req).await;
                echo_reply(&captured)
            })
        });
        EchoServer {
            hits,
            server: Served::start("ai-echo", None, handler).await,
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.server.addr.port())
    }

    /// Requests received so far.
    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

/// Answers `502` to every request (`CONNECT` and absolute-form targets too) and
/// counts them: a proxy or a redirect target that must not be used.
pub struct Recorder {
    hits: Arc<AtomicUsize>,
    server: Served,
}

impl Recorder {
    pub async fn start() -> Recorder {
        let hits = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&hits);
        let handler: Handler = Arc::new(move |req| {
            count.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                drop(capture(req).await);
                full(StatusCode::BAD_GATEWAY, "text/plain", Bytes::new())
            })
        });
        Recorder {
            hits,
            server: Served::start("ai-recorder", None, handler).await,
        }
    }

    /// `http://127.0.0.1:<port>`.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.server.addr.port())
    }

    /// Requests received so far.
    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

/// A port on `127.0.0.1` nothing listens on (bound, then released).
pub fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

// ---------------------------------------------------------------- replies

async fn capture(req: Request<Incoming>) -> Captured {
    let (parts, body) = req.into_parts();
    let body = body
        .collect()
        .await
        .map(|b| b.to_bytes().to_vec())
        .unwrap_or_default();
    Captured {
        method: parts.method.as_str().to_owned(),
        path: parts
            .uri
            .path_and_query()
            .map_or_else(|| parts.uri.to_string(), |p| p.as_str().to_owned()),
        headers: parts
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect(),
        body,
    }
}

fn full(status: StatusCode, content_type: &str, body: impl Into<Bytes>) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(Full::new(body.into()).boxed_unsync())
        .unwrap()
}

async fn provider_reply(
    script: &FakeScript,
    req: &Captured,
    replies: &Mutex<VecDeque<FakeReply>>,
) -> Response<Body> {
    if let Some(location) = &script.redirect_to {
        return Response::builder()
            .status(StatusCode::FOUND)
            .header("location", location)
            .body(Full::new(Bytes::new()).boxed_unsync())
            .unwrap();
    }
    let path = req.path.split('?').next().unwrap_or_default();
    let route = |suffix: &str| path == format!("{}{suffix}", script.prefix);
    let (chat, models) = match script.format {
        FakeFormat::Anthropic => ("/v1/messages", "/v1/models"),
        FakeFormat::OpenAi => ("/v1/chat/completions", "/v1/models"),
        FakeFormat::Ollama => ("/api/chat", "/api/tags"),
    };
    if req.method == Method::GET.as_str() && route(models) {
        return models_reply(script);
    }
    if req.method != Method::POST.as_str() || !route(chat) {
        return full(StatusCode::NOT_FOUND, "text/plain", "not found");
    }
    if let Stall::BeforeHead(ms) = script.stall {
        sleep(Duration::from_millis(ms)).await;
    }
    if script.status != 200 {
        let status = StatusCode::from_u16(script.status).unwrap();
        let mut reply = Response::builder()
            .status(status)
            .header("content-type", "application/json");
        if let Some(secs) = script.retry_after {
            reply = reply.header("retry-after", secs.to_string());
        }
        let body = script.error_body.clone().unwrap_or_default();
        return reply
            .body(Full::new(Bytes::from(body)).boxed_unsync())
            .unwrap();
    }
    if let Err(reason) = check_history(script.format, &req.body) {
        let body =
            serde_json::json!({"error": {"message": format!("invalid tool history: {reason}")}});
        return full(
            StatusCode::BAD_REQUEST,
            "application/json",
            body.to_string(),
        );
    }
    let reply = replies.lock().unwrap().pop_front();
    stream_reply(script, reply)
}

/// Checks the tool-use history of a chat request that offers `tools`; the reason
/// of the first violation.
fn check_history(format: FakeFormat, body: &[u8]) -> Result<(), String> {
    use serde_json::Value;
    let Ok(body) = serde_json::from_slice::<Value>(body) else {
        return Ok(());
    };
    if body.get("tools").is_none() {
        return Ok(());
    }
    let empty = Vec::new();
    let messages = body["messages"].as_array().unwrap_or(&empty);
    for (i, message) in messages.iter().enumerate() {
        let next = messages.get(i + 1);
        match format {
            FakeFormat::Anthropic => {
                let Some(content) = message["content"].as_array() else {
                    continue;
                };
                if content
                    .iter()
                    .any(|b| b["type"] == "text" && b["text"].as_str().is_none_or(str::is_empty))
                {
                    return Err(format!("message {i} has an empty text block"));
                }
                let mut text_seen = false;
                for block in content {
                    match block["type"].as_str() {
                        Some("text") => text_seen = true,
                        Some("tool_result") if text_seen => {
                            return Err(format!("message {i} has a tool_result after text"));
                        }
                        _ => {}
                    }
                }
                if message["role"] != "assistant" {
                    continue;
                }
                let results: Vec<&Value> = next
                    .filter(|m| m["role"] == "user")
                    .and_then(|m| m["content"].as_array())
                    .map(|c| {
                        c.iter()
                            .filter(|b| b["type"] == "tool_result")
                            .map(|b| &b["tool_use_id"])
                            .collect()
                    })
                    .unwrap_or_default();
                for block in content.iter().filter(|b| b["type"] == "tool_use") {
                    if !results.contains(&&block["id"]) {
                        return Err(format!("tool_use {} has no tool_result", block["id"]));
                    }
                }
            }
            FakeFormat::OpenAi => {
                let Some(calls) = message["tool_calls"].as_array() else {
                    continue;
                };
                let answered: Vec<&Value> = messages[i + 1..]
                    .iter()
                    .take_while(|m| m["role"] == "tool")
                    .map(|m| &m["tool_call_id"])
                    .collect();
                for call in calls {
                    if !call["function"]["arguments"].is_string() {
                        return Err(format!(
                            "tool call {} arguments is not a string",
                            call["id"]
                        ));
                    }
                    if !answered.contains(&&call["id"]) {
                        return Err(format!("tool call {} has no tool message", call["id"]));
                    }
                }
            }
            FakeFormat::Ollama => {
                let Some(calls) = message["tool_calls"].as_array() else {
                    continue;
                };
                let tools: Vec<&Value> = messages[i + 1..]
                    .iter()
                    .take_while(|m| m["role"] == "tool")
                    .collect();
                if tools.len() < calls.len() || tools.iter().any(|m| !m["tool_name"].is_string()) {
                    return Err(format!(
                        "tool calls of message {i} have no tool message with tool_name"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `args` in two parts (one empty part when `args` is empty).
fn halves(args: &str) -> Vec<&str> {
    if args.is_empty() {
        return vec![""];
    }
    let mid = args
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| i >= args.len() / 2)
        .unwrap_or(0);
    let (a, b) = args.split_at(mid);
    vec![a, b]
}

fn models_reply(script: &FakeScript) -> Response<Body> {
    let body = script.models_body.clone().unwrap_or_else(|| {
        let list = match script.format {
            FakeFormat::Anthropic | FakeFormat::OpenAi => serde_json::json!({
                "data": script.models.iter().map(|id| serde_json::json!({"id": id})).collect::<Vec<_>>()
            }),
            FakeFormat::Ollama => serde_json::json!({
                "models": script.models.iter().map(|name| serde_json::json!({"name": name})).collect::<Vec<_>>()
            }),
        };
        list.to_string()
    });
    full(
        StatusCode::from_u16(script.models_status).unwrap(),
        "application/json",
        body,
    )
}

/// One piece of a streamed chat reply.
enum Piece {
    /// Sent at once.
    Head(Vec<u8>),
    /// A delta (the stall rules apply), possibly cut into several chunks.
    Delta(Vec<Vec<u8>>),
    /// Sent at once after the last delta.
    Tail(Vec<u8>),
}

fn sse(event: Option<&str>, data: &serde_json::Value) -> Vec<u8> {
    match event {
        Some(event) => format!("event: {event}\ndata: {data}\n\n").into_bytes(),
        None => format!("data: {data}\n\n").into_bytes(),
    }
}

fn pieces(script: &FakeScript, reply: Option<FakeReply>) -> Vec<Piece> {
    use serde_json::json;
    let (deltas, calls) = match reply {
        None => (script.deltas.clone(), Vec::new()),
        Some(FakeReply::Text(deltas)) => (deltas, Vec::new()),
        Some(FakeReply::Tools { text, calls }) => (
            if text.is_empty() {
                Vec::new()
            } else {
                vec![text]
            },
            calls,
        ),
    };
    let mut out = Vec::new();
    let error_after = |out: &mut Vec<Piece>, index: usize| -> bool {
        if !(script.error_mid_stream && index == 0) {
            return false;
        }
        let error = match script.format {
            FakeFormat::Anthropic => sse(
                Some("error"),
                &json!({"type": "error", "error": {"message": "overloaded"}}),
            ),
            FakeFormat::OpenAi => sse(None, &json!({"error": {"message": "overloaded"}})),
            FakeFormat::Ollama => format!("{}\n", json!({"error": "overloaded"})).into_bytes(),
        };
        out.push(Piece::Tail(error));
        true
    };
    match script.format {
        FakeFormat::Anthropic => {
            out.push(Piece::Head(sse(
                Some("message_start"),
                &json!({"type": "message_start", "message": {"id": "msg_fake", "type": "message", "role": "assistant", "content": []}}),
            )));
            out.push(Piece::Head(sse(Some("ping"), &json!({"type": "ping"}))));
            for (i, d) in deltas.iter().enumerate() {
                out.push(Piece::Delta(vec![sse(
                    Some("content_block_delta"),
                    &json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": d}}),
                )]));
                if error_after(&mut out, i) {
                    return out;
                }
            }
            let base = usize::from(!deltas.is_empty());
            for (i, (id, name, args)) in calls.iter().enumerate() {
                let index = base + i;
                out.push(Piece::Tail(sse(
                    Some("content_block_start"),
                    &json!({"type": "content_block_start", "index": index, "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}}),
                )));
                for part in halves(args) {
                    out.push(Piece::Tail(sse(
                        Some("content_block_delta"),
                        &json!({"type": "content_block_delta", "index": index, "delta": {"type": "input_json_delta", "partial_json": part}}),
                    )));
                }
                out.push(Piece::Tail(sse(
                    Some("content_block_stop"),
                    &json!({"type": "content_block_stop", "index": index}),
                )));
            }
            if !calls.is_empty() {
                out.push(Piece::Tail(sse(
                    Some("message_delta"),
                    &json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}}),
                )));
            }
            out.push(Piece::Tail(sse(
                Some("message_stop"),
                &json!({"type": "message_stop"}),
            )));
        }
        FakeFormat::OpenAi => {
            for (i, d) in deltas.iter().enumerate() {
                out.push(Piece::Delta(vec![sse(
                    None,
                    &json!({"choices": [{"delta": {"content": d}}]}),
                )]));
                if error_after(&mut out, i) {
                    return out;
                }
            }
            for (index, (id, name, args)) in calls.iter().enumerate() {
                out.push(Piece::Tail(sse(
                    None,
                    &json!({"choices": [{"delta": {"tool_calls": [{"index": index, "id": id, "type": "function", "function": {"name": name, "arguments": ""}}]}}]}),
                )));
                if args.is_empty() {
                    continue;
                }
                for part in halves(args) {
                    out.push(Piece::Tail(sse(
                        None,
                        &json!({"choices": [{"delta": {"tool_calls": [{"index": index, "function": {"arguments": part}}]}}]}),
                    )));
                }
            }
            if !calls.is_empty() {
                out.push(Piece::Tail(sse(
                    None,
                    &json!({"choices": [{"delta": {}, "finish_reason": "tool_calls"}]}),
                )));
            }
            out.push(Piece::Tail(b"data: [DONE]\n\n".to_vec()));
        }
        FakeFormat::Ollama => {
            for (i, d) in deltas.iter().enumerate() {
                let line =
                    format!("{}\n", json!({"message": {"content": d}, "done": false})).into_bytes();
                // Cut mid-line: a client must join chunks before splitting lines.
                let (a, b) = line.split_at(line.len() / 2);
                out.push(Piece::Delta(vec![a.to_vec(), b.to_vec()]));
                if error_after(&mut out, i) {
                    return out;
                }
            }
            if !calls.is_empty() {
                let calls: Vec<serde_json::Value> = calls
                    .iter()
                    .map(|(_, name, args)| {
                        let arguments = serde_json::from_str::<serde_json::Value>(args)
                            .unwrap_or_else(|_| json!({}));
                        json!({"function": {"name": name, "arguments": arguments}})
                    })
                    .collect();
                out.push(Piece::Tail(
                    format!(
                        "{}\n",
                        json!({"message": {"role": "assistant", "content": "", "tool_calls": calls}, "done": false})
                    )
                    .into_bytes(),
                ));
            }
            out.push(Piece::Tail(
                format!("{}\n", json!({"done": true})).into_bytes(),
            ));
        }
    }
    out
}

fn stream_reply(script: &FakeScript, reply: Option<FakeReply>) -> Response<Body> {
    let content_type = match script.format {
        FakeFormat::Anthropic | FakeFormat::OpenAi => "text/event-stream",
        FakeFormat::Ollama => "application/x-ndjson",
    };
    let (tx, rx) = mpsc::channel::<Bytes>(16);
    let pieces = pieces(script, reply);
    let stall = script.stall;
    tokio::spawn(async move {
        let mut deltas = 0;
        for piece in pieces {
            let (chunks, delta) = match piece {
                Piece::Head(bytes) | Piece::Tail(bytes) => (vec![bytes], false),
                Piece::Delta(chunks) => {
                    if let Stall::Drip(ms) = stall {
                        sleep(Duration::from_millis(ms)).await;
                    }
                    (chunks, true)
                }
            };
            for chunk in chunks {
                if tx.send(Bytes::from(chunk)).await.is_err() {
                    return;
                }
            }
            if delta {
                deltas += 1;
                if let (Stall::MidStream(ms), 1) = (stall, deltas) {
                    sleep(Duration::from_millis(ms)).await;
                }
            }
        }
    });
    let frames = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv()
            .await
            .map(|bytes| (Ok::<_, Infallible>(Frame::data(bytes)), rx))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", content_type)
        .header("cache-control", "no-cache")
        .body(StreamBody::new(frames).boxed_unsync())
        .unwrap()
}

fn echo_reply(req: &Captured) -> Response<Body> {
    let path = req.path.split('?').next().unwrap_or_default();
    match (req.method.as_str(), path) {
        ("POST", "/post") => full(StatusCode::OK, "application/json", ECHO_POST),
        ("POST", "/echo") => full(StatusCode::OK, "application/json", reflect(req)),
        ("GET", "/uuid") => full(StatusCode::OK, "application/json", ECHO_UUID),
        ("GET", "/big") => full(StatusCode::OK, "application/json", sized_json(40_960)),
        ("GET", "/small") => full(StatusCode::OK, "application/json", sized_json(1_024)),
        ("GET", "/png") => {
            let mut png = PNG_MAGIC.to_vec();
            png.resize(2_000, 0);
            full(StatusCode::OK, "image/png", png)
        }
        ("GET", "/fail") => full(
            StatusCode::INTERNAL_SERVER_ERROR,
            "application/json",
            r#"{"error":"boom"}"#,
        ),
        _ => full(StatusCode::NOT_FOUND, "text/plain", "not found"),
    }
}

/// `{"method", "path", "query", "headers": {<lowercase name>: value}, "body"}` of `req`
/// (`query` without `?`, the body as UTF-8 text).
fn reflect(req: &Captured) -> String {
    let (path, query) = req.path.split_once('?').unwrap_or((&req.path, ""));
    let headers: serde_json::Map<String, serde_json::Value> = (req.headers.iter())
        .map(|(name, value)| (name.clone(), value.clone().into()))
        .collect();
    serde_json::json!({
        "method": req.method,
        "path": path,
        "query": query,
        "headers": headers,
        "body": String::from_utf8_lossy(&req.body),
    })
    .to_string()
}

/// A JSON array of objects holding `team@example.com`, exactly `len` bytes long.
fn sized_json(len: usize) -> String {
    // `{"pad":""}`: the last object fills the rest with `x`.
    const PAD: usize = 10;
    let mut items: Vec<String> = Vec::new();
    // Brackets, the items so far and a comma after each (the last before the pad).
    let used = |items: &[String]| 2 + items.iter().map(String::len).sum::<usize>() + items.len();
    loop {
        let item = format!(r#"{{"id":{},"email":"team@example.com"}}"#, items.len());
        if used(&items) + item.len() + 1 + PAD > len {
            break;
        }
        items.push(item);
    }
    let fill = len - used(&items) - PAD;
    items.push(format!(r#"{{"pad":"{}"}}"#, "x".repeat(fill)));
    format!("[{}]", items.join(","))
}

// ---------------------------------------------------------------- server

/// A hyper HTTP/1.1 server on `127.0.0.1` on its own thread; dropping it stops it.
struct Served {
    addr: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Served {
    async fn start(name: &str, acceptor: Option<TlsAcceptor>, handler: Handler) -> Served {
        let (addr_tx, addr_rx) = oneshot::channel();
        let (stop, stopped) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("fixture runtime");
                runtime.block_on(async move {
                    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
                        .await
                        .expect("fixture bind");
                    addr_tx
                        .send(listener.local_addr().expect("fixture addr"))
                        .unwrap();
                    tokio::spawn(accept(listener, acceptor, handler));
                    let _ = stopped.await;
                });
            })
            .expect("fixture thread");
        Served {
            addr: addr_rx.await.expect("fixture listening"),
            stop: Some(stop),
            thread: Some(thread),
        }
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn accept(listener: TcpListener, acceptor: Option<TlsAcceptor>, handler: Handler) {
    loop {
        let Ok((tcp, _)) = listener.accept().await else {
            continue;
        };
        let acceptor = acceptor.clone();
        let handler = Arc::clone(&handler);
        tokio::spawn(async move {
            let service = service_fn(move |req| {
                let reply = handler(req);
                async move { Ok::<_, Infallible>(reply.await) }
            });
            let http = hyper::server::conn::http1::Builder::new();
            match acceptor {
                Some(acceptor) => {
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        let _ = http.serve_connection(TokioIo::new(tls), service).await;
                    }
                }
                None => {
                    let _ = http.serve_connection(TokioIo::new(tcp), service).await;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// One raw HTTP/1.1 exchange with `base`; the whole response as text.
    async fn exchange(base: &str, method: &str, path: &str, body: &str) -> String {
        let addr = base.trim_start_matches("http://");
        let addr = addr.split('/').next().unwrap();
        let mut tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nhost: {addr}\r\nx-tenant: t1\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        tcp.write_all(head.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        tcp.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[tokio::test]
    async fn anthropic_route_streams_the_deltas_and_records_the_request() {
        let p = FakeProvider::start(FakeScript {
            prefix: "/gw".into(),
            ..FakeScript::default()
        })
        .await;
        assert!(p.base_url().ends_with("/gw"), "{}", p.base_url());
        let reply = exchange(&p.base_url(), "POST", "/gw/v1/messages", "{}").await;
        let stop = reply.find("event: message_stop").unwrap();
        let hel = reply.find(r#""text":"Hel""#).unwrap();
        let lo = reply.find(r#""text":"lo""#).unwrap();
        assert!(hel < lo && lo < stop, "{reply}");
        let got = p.requests();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "/gw/v1/messages");
        assert!(got[0].headers.contains(&("x-tenant".into(), "t1".into())));
        assert_eq!(got[0].body, b"{}");
    }

    #[tokio::test]
    async fn ollama_models_route_and_error_status() {
        let p = FakeProvider::start(FakeScript {
            format: FakeFormat::Ollama,
            status: 429,
            retry_after: Some(7),
            ..FakeScript::default()
        })
        .await;
        let tags = exchange(&p.base_url(), "GET", "/api/tags", "").await;
        assert!(
            tags.contains(r#"{"models":[{"name":"m-a"},{"name":"m-b"}]}"#),
            "{tags}"
        );
        let chat = exchange(&p.base_url(), "POST", "/api/chat", "{}").await;
        assert!(chat.starts_with("HTTP/1.1 429"), "{chat}");
        assert!(chat.contains("retry-after: 7"), "{chat}");
    }

    #[tokio::test]
    async fn echo_and_recorder_count_their_hits() {
        let s = EchoServer::start().await;
        let post = exchange(&s.url(), "POST", "/post", "{}").await;
        assert!(post.contains(ECHO_POST), "{post}");
        let fail = exchange(&s.url(), "GET", "/fail", "").await;
        assert!(fail.starts_with("HTTP/1.1 500"), "{fail}");
        let echo = exchange(&s.url(), "POST", "/echo?api_key=k1", r#"{"t":"v"}"#).await;
        let json = &echo[echo.find("\r\n\r\n").unwrap() + 4..];
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(json["method"], "POST");
        assert_eq!(json["path"], "/echo");
        assert_eq!(json["query"], "api_key=k1");
        assert_eq!(json["headers"]["x-tenant"], "t1");
        assert_eq!(json["body"], r#"{"t":"v"}"#);
        assert_eq!(s.hits(), 3);
        let r = Recorder::start().await;
        let any = exchange(&r.url(), "GET", "http://elsewhere/x", "").await;
        assert!(any.starts_with("HTTP/1.1 502"), "{any}");
        assert_eq!(r.hits(), 1);
        let port = closed_port();
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn sized_json_is_exactly_the_asked_length_and_valid() {
        for len in [1_024, 40_960] {
            let text = sized_json(len);
            assert_eq!(text.len(), len);
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert!(text.contains("team@example.com"), "{value}");
        }
    }
}
