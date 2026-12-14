//! The client against the stdio fixture `files-mcp.mjs`; a scripted transport where
//! the fixture cannot send the message under test.
#![cfg(feature = "fixture")]

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_model::{
    McpCallKind, McpCallResult, McpEra, McpServerInfo, MessageDir, MessageKind, RpcInfo,
};
use serde_json::{Value, json};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    Client, ClientInfo, LEGACY_ACCEPTED, LEGACY_VERSION, LIST_CAP, LogLine, MODERN_VERSION,
};
use crate::error::McpError;
use crate::fixture::stdio_script;
use crate::stdio::{StdioTransport, split_command};
use crate::transport::{Incoming, Transport};

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_INFO_KEY: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const LEGACY: &[&str] = &["--era", "legacy"];
const MODERN: &[&str] = &["--era", "modern"];
const WAIT: Duration = Duration::from_secs(10);

fn info() -> ClientInfo {
    ClientInfo {
        name: "Sendrook".to_owned(),
        version: "0.1.0".to_owned(),
    }
}

/// One `LogLine` and when the test received it.
struct Line {
    at: Instant,
    dir: MessageDir,
    kind: MessageKind,
    raw: String,
    rpc: Option<RpcInfo>,
}

impl Line {
    fn rpc_json(&self) -> Value {
        if self.kind != MessageKind::Rpc {
            return Value::Null;
        }
        serde_json::from_str(&self.raw).unwrap_or(Value::Null)
    }

    fn is_sent(&self) -> bool {
        self.dir == MessageDir::Sent && self.kind == MessageKind::Rpc
    }

    fn is_received(&self) -> bool {
        self.dir == MessageDir::Received && self.kind == MessageKind::Rpc
    }
}

/// Everything the client logged, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<Line>>>);

impl Log {
    fn start() -> (mpsc::Sender<LogLine>, Log) {
        let (tx, mut rx) = mpsc::channel::<LogLine>(256);
        let log = Log::default();
        let sink = log.clone();
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                sink.0.lock().expect("log").push(Line {
                    at: Instant::now(),
                    dir: line.dir,
                    kind: line.kind,
                    raw: line.raw,
                    rpc: line.rpc,
                });
            }
        });
        (tx, log)
    }

    /// Waits until `done` holds for the lines logged so far.
    async fn wait_for(&self, what: &str, done: impl Fn(&[Line]) -> bool) {
        let deadline = Instant::now() + WAIT;
        loop {
            if done(&self.0.lock().expect("log")) {
                return;
            }
            assert!(Instant::now() < deadline, "not logged: {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn sent(&self) -> Vec<Value> {
        let lines = self.0.lock().expect("log");
        lines
            .iter()
            .filter(|l| l.is_sent())
            .map(Line::rpc_json)
            .collect()
    }

    /// Id of the `tools/call` request for tool `name`.
    async fn call_id(&self, name: &str) -> Value {
        let is_call = |m: &Value| m["method"] == "tools/call" && m["params"]["name"] == name;
        self.wait_for("tools/call request", |lines| {
            lines.iter().any(|l| l.is_sent() && is_call(&l.rpc_json()))
        })
        .await;
        let call = self.sent().into_iter().find(is_call).expect("tools/call");
        call["id"].clone()
    }
}

/// `files-mcp.mjs` with `args`, wrapped in a `StdioTransport`.
fn node(args: &[&str]) -> (Child, StdioTransport, mpsc::Receiver<Incoming>) {
    let mut argv = vec![stdio_script().display().to_string()];
    argv.extend(args.iter().map(|a| (*a).to_owned()));
    spawn("node", &argv)
}

fn spawn(program: &str, args: &[String]) -> (Child, StdioTransport, mpsc::Receiver<Incoming>) {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn node");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let stderr = child.stderr.take().expect("stderr");
    let (transport, incoming) = StdioTransport::new(stdin, stdout, stderr);
    (child, transport, incoming)
}

struct Session {
    client: Client,
    server: McpServerInfo,
    log: Log,
    _child: Child,
}

async fn connect(args: &[&str]) -> (Result<(Client, McpServerInfo), McpError>, Log, Child) {
    let (child, transport, incoming) = node(args);
    let (tx, log) = Log::start();
    let connected = Client::connect(transport, incoming, info(), tx, WAIT).await;
    (connected, log, child)
}

async fn open(args: &[&str]) -> Session {
    let (connected, log, child) = connect(args).await;
    let (client, server) = connected.unwrap_or_else(|e| panic!("connect {args:?}: {e}"));
    Session {
        client,
        server,
        log,
        _child: child,
    }
}

#[tokio::test]
async fn ac12_a_split_argv_reaches_ready_within_5s() {
    let line = format!("node \"{}\" --era legacy", stdio_script().display());
    let argv = split_command(&line).expect("split");
    let (_child, transport, incoming) = spawn(&argv[0], &argv[1..]);
    let (tx, _log) = Log::start();
    let started = Instant::now();
    let (_client, server) = Client::connect(transport, incoming, info(), tx, WAIT)
        .await
        .expect("connect");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(server.era, McpEra::Legacy);
}

#[tokio::test]
async fn ac12_c_stderr_line_is_logged_as_info_stderr() {
    let s = open(LEGACY).await;
    s.log
        .wait_for("stderr line", |lines| {
            lines.iter().any(|l| {
                l.dir == MessageDir::Info
                    && l.kind == MessageKind::Stderr
                    && l.raw == "files-mcp ready"
            })
        })
        .await;
}

#[tokio::test]
async fn ac13_a_modern_probe_carries_meta() {
    let s = open(MODERN).await;
    let sent = s.log.sent();
    let probe = &sent[0];
    assert_eq!(probe["method"], "server/discover");
    let meta = &probe["params"]["_meta"];
    assert_eq!(meta[VERSION_KEY], MODERN_VERSION);
    assert_eq!(meta[VERSION_KEY], "2026-07-28");
    assert_eq!(meta[CLIENT_INFO_KEY]["name"], "Sendrook");
    assert!(!meta[CAPABILITIES_KEY].is_null());
    assert!(sent.iter().all(|m| m["method"] != "initialize"));
}

#[tokio::test]
async fn ac13_b_modern_requests_carry_the_same_meta() {
    let s = open(MODERN).await;
    s.client.list(McpCallKind::Tool).await.expect("list");
    s.client
        .call(
            McpCallKind::Tool,
            "search_files",
            Some(json!({"pattern": "**/*.yaml"})),
            CancellationToken::new(),
        )
        .await
        .expect("call");
    s.log.call_id("search_files").await;
    let requests: Vec<Value> = s
        .log
        .sent()
        .into_iter()
        .filter(|m| m.get("method").is_some() && m.get("id").is_some())
        .collect();
    assert!(requests.len() >= 4, "discover + 2 tools/list + tools/call");
    for request in &requests {
        assert_eq!(
            request["params"]["_meta"][VERSION_KEY], "2026-07-28",
            "{request}"
        );
    }
}

#[tokio::test]
async fn ac13_d_legacy_falls_back_to_initialize() {
    let s = open(LEGACY).await;
    s.log
        .wait_for("notifications/initialized", |lines| {
            lines
                .iter()
                .any(|l| l.is_sent() && l.rpc_json()["method"] == "notifications/initialized")
        })
        .await;
    let methods: Vec<Value> = s
        .log
        .sent()
        .into_iter()
        .filter(|m| m.get("method").is_some())
        .collect();
    let names: Vec<&str> = methods
        .iter()
        .filter_map(|m| m["method"].as_str())
        .collect();
    assert_eq!(
        names[..3],
        ["server/discover", "initialize", "notifications/initialized"]
    );
    let probe_id = methods[0]["id"].clone();
    let lines = s.log.0.lock().expect("log");
    assert!(lines.iter().any(|l| l.is_received()
        && l.rpc_json()["id"] == probe_id
        && l.rpc_json()["error"]["code"] == -32601));
    let init = &methods[1]["params"];
    assert_eq!(init["protocolVersion"], LEGACY_VERSION);
    assert_eq!(init["protocolVersion"], "2025-11-25");
    assert_eq!(init["capabilities"], json!({}));
    assert_eq!(init["clientInfo"]["name"], "Sendrook");
}

#[tokio::test]
async fn ac13_h_ready_describes_the_server() {
    let cases: &[(&[&str], McpEra, &str)] = &[
        (MODERN, McpEra::Modern, "2026-07-28"),
        (LEGACY, McpEra::Legacy, "2025-11-25"),
    ];
    for (args, era, version) in cases {
        let s = open(args).await;
        assert_eq!(s.server.era, *era, "{args:?}");
        assert_eq!(s.server.protocol_version, *version, "{args:?}");
        assert_eq!(s.server.name, "files-mcp");
        assert_eq!(s.server.version, "1.0.0");
        assert!(
            s.server.tools && s.server.resources && s.server.prompts,
            "{args:?}"
        );
    }
}

#[tokio::test]
async fn ac13_j_any_probe_error_falls_back_to_legacy() {
    let s = open(&["--era", "legacy-32602"]).await;
    assert_eq!(s.server.era, McpEra::Legacy);
    let names: Vec<Value> = s
        .log
        .sent()
        .into_iter()
        .map(|m| m["method"].clone())
        .collect();
    assert_eq!(names[0], "server/discover");
    assert_eq!(names[1], "initialize");
}

#[tokio::test]
async fn ac13_j_silent_probe_falls_back_after_3s() {
    let s = open(&["--era", "legacy-silent"]).await;
    assert_eq!(s.server.era, McpEra::Legacy);
    let lines = s.log.0.lock().expect("log");
    let at = |method: &str| {
        lines
            .iter()
            .find(|l| l.is_sent() && l.rpc_json()["method"] == method)
            .map(|l| l.at)
            .unwrap_or_else(|| panic!("{method} not sent"))
    };
    let gap = at("initialize") - at("server/discover");
    assert!(gap >= Duration::from_secs(3), "{gap:?}");
    assert!(gap < Duration::from_secs(4), "{gap:?}");
}

#[tokio::test]
async fn ac13_k_legacy_version_must_be_accepted() {
    let mut cases: Vec<(&str, bool)> = vec![("1999-01-01", false), ("2024-11-05", true)];
    cases.extend(LEGACY_ACCEPTED.iter().map(|v| (*v, true)));
    for (version, accepted) in cases {
        let (connected, _log, _child) = connect(&["--era", "legacy", "--version", version]).await;
        match connected {
            Ok((_, server)) => {
                assert!(accepted, "{version} accepted");
                assert_eq!(server.era, McpEra::Legacy);
                assert_eq!(server.protocol_version, version);
            }
            Err(McpError::VersionUnsupported { version: got }) => {
                assert!(!accepted, "{version} refused");
                assert_eq!(got, version);
            }
            Err(e) => panic!("{version}: {e}"),
        }
    }
}

#[tokio::test]
async fn ac14_a_tools_list_follows_the_cursor() {
    let s = open(LEGACY).await;
    let tools = s.client.list(McpCallKind::Tool).await.expect("list");
    assert_eq!(tools.len(), 6);
    let is_list = |l: &Line| l.is_sent() && l.rpc_json()["method"] == "tools/list";
    s.log
        .wait_for("second tools/list", |lines| {
            lines.iter().filter(|l| is_list(l)).count() >= 2
        })
        .await;
    let lists: Vec<Value> = s
        .log
        .sent()
        .into_iter()
        .filter(|m| m["method"] == "tools/list")
        .collect();
    assert_eq!(lists[1]["params"]["cursor"], "p2");
}

#[tokio::test]
async fn ac14_b_tool_schema_and_hints() {
    let s = open(LEGACY).await;
    let tools = s.client.list(McpCallKind::Tool).await.expect("list");
    let search = tools
        .iter()
        .find(|t| t.name == "search_files")
        .expect("search_files");
    let schema: Value =
        serde_json::from_str(search.schema_json.as_deref().expect("schema_json")).expect("schema");
    assert_eq!(
        schema,
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string"},
                "contains": {"type": "string"},
                "limit": {"type": "integer", "default": 20}
            },
            "required": ["pattern"]
        })
    );
    for tool in &tools {
        assert_eq!(tool.destructive, tool.name == "write_file", "{}", tool.name);
    }
    let read = tools
        .iter()
        .find(|t| t.name == "read_file")
        .expect("read_file");
    assert!(read.read_only);
}

#[tokio::test]
async fn ac14_c_resources_and_prompts() {
    let s = open(LEGACY).await;
    let resources = s
        .client
        .list(McpCallKind::Resource)
        .await
        .expect("resources");
    assert_eq!(resources.len(), 3);
    let mut uris: Vec<&str> = resources.iter().filter_map(|r| r.uri.as_deref()).collect();
    uris.sort_unstable();
    assert_eq!(
        uris,
        [
            "file:///fixtures/dev.env.yaml",
            "file:///fixtures/logo.png",
            "file:///fixtures/readme.md"
        ]
    );
    assert!(resources.iter().all(|r| r.mime_type.is_some()));

    let prompts = s.client.list(McpCallKind::Prompt).await.expect("prompts");
    assert_eq!(prompts.len(), 2);
    let summarize = prompts
        .iter()
        .find(|p| p.name == "summarize")
        .expect("summarize");
    let schema: Value =
        serde_json::from_str(summarize.schema_json.as_deref().expect("schema_json"))
            .expect("schema");
    let required = schema["required"].as_array().expect("required");
    assert!(required.contains(&json!("topic")), "{schema}");
}

async fn call(
    s: &Session,
    kind: McpCallKind,
    name: &str,
    arguments: Option<Value>,
) -> Result<McpCallResult, McpError> {
    s.client
        .call(kind, name, arguments, CancellationToken::new())
        .await
}

#[tokio::test]
async fn ac14_d_search_files_result() {
    let s = open(LEGACY).await;
    let arguments = json!({"pattern": "**/*.yaml", "contains": "baseUrl", "limit": 5});
    let result = call(&s, McpCallKind::Tool, "search_files", Some(arguments))
        .await
        .expect("call");
    assert!(!result.is_error);
    assert!(
        result.result_json.contains("environments/dev.env.yaml"),
        "{}",
        result.result_json
    );
    assert!(result.elapsed_ms > 0);
}

#[tokio::test]
async fn ac14_e_tool_error_is_a_result() {
    let s = open(LEGACY).await;
    let result = call(
        &s,
        McpCallKind::Tool,
        "search_files",
        Some(json!({"pattern": ""})),
    )
    .await
    .expect("call");
    assert!(result.is_error);
}

#[tokio::test]
async fn ac14_f_read_resource() {
    let s = open(LEGACY).await;
    let result = call(
        &s,
        McpCallKind::Resource,
        "file:///fixtures/readme.md",
        None,
    )
    .await
    .expect("read");
    assert!(
        result.result_json.contains("# Fixtures"),
        "{}",
        result.result_json
    );
}

#[tokio::test]
async fn ac14_g_get_prompt() {
    let s = open(LEGACY).await;
    let result = call(
        &s,
        McpCallKind::Prompt,
        "summarize",
        Some(json!({"topic": "Sendrook"})),
    )
    .await
    .expect("prompt");
    assert!(
        result.result_json.contains("Summarize Sendrook"),
        "{}",
        result.result_json
    );
}

#[tokio::test]
async fn ac14_h_unknown_tool_is_rpc_error() {
    let s = open(LEGACY).await;
    match call(&s, McpCallKind::Tool, "nope", Some(json!({}))).await {
        Err(McpError::RpcError { code, message }) => {
            assert_eq!(code, -32602);
            assert_eq!(message, "Unknown tool");
        }
        other => panic!("{other:?}"),
    }
}

// text branch (`{"pattern":` → line/column) is parsed by the engine and measured there
#[tokio::test]
async fn ac14_i_non_object_arguments_are_invalid() {
    let s = open(LEGACY).await;
    let got = s
        .client
        .call(
            McpCallKind::Tool,
            "search_files",
            Some(json!([1])),
            CancellationToken::new(),
        )
        .await;
    assert!(
        matches!(got, Err(McpError::ArgumentsInvalid { .. })),
        "{got:?}"
    );
    assert_eq!(got.expect_err("invalid").code(), "mcp.arguments_invalid");
}

#[tokio::test]
async fn ac14_k_endless_pages_stop_at_list_cap() {
    let s = open(&["--era", "legacy", "--endless-pages"]).await;
    let tools = tokio::time::timeout(WAIT, s.client.list(McpCallKind::Tool))
        .await
        .expect("list does not hang")
        .expect("list");
    assert_eq!(LIST_CAP, 1000);
    assert_eq!(tools.len(), 1000);
    s.log
        .wait_for("mcp.list_truncated warning", |lines| {
            lines
                .iter()
                .any(|l| l.raw.contains("mcp.list_truncated") && l.raw.contains("tool"))
        })
        .await;
}

#[tokio::test]
async fn ac15_a_progress_is_logged_before_the_result() {
    let s = open(LEGACY).await;
    let result = s
        .client
        .call(
            McpCallKind::Tool,
            "slow",
            Some(json!({})),
            CancellationToken::new(),
        )
        .await
        .expect("slow");
    assert!(!result.is_error);
    let id = s.log.call_id("slow").await;
    let is_result = |l: &Line| l.is_received() && l.rpc_json()["id"] == id;
    s.log
        .wait_for("slow result", |lines| lines.iter().any(&is_result))
        .await;
    let lines = s.log.0.lock().expect("log");
    let progress = lines
        .iter()
        .position(|l| {
            l.dir == MessageDir::Received
                && l.kind == MessageKind::Rpc
                && l.rpc.as_ref().and_then(|r| r.method.as_deref())
                    == Some("notifications/progress")
        })
        .expect("progress line");
    let done = lines.iter().position(&is_result).expect("result line");
    assert!(progress < done);
}

#[tokio::test]
async fn ac15_c_server_requests_are_answered() {
    let s = open(LEGACY).await;
    let answered = |lines: &[Line], id: &str| {
        lines
            .iter()
            .find(|l| {
                l.is_sent() && l.rpc_json()["id"] == id && l.rpc_json().get("method").is_none()
            })
            .map(Line::rpc_json)
    };
    let asked = |lines: &[Line], id: &str, method: &str| {
        lines.iter().any(|l| {
            l.is_received() && l.rpc_json()["id"] == id && l.rpc_json()["method"] == method
        })
    };
    s.log
        .wait_for("answers to s1 and s2", |lines| {
            answered(lines, "s1").is_some() && answered(lines, "s2").is_some()
        })
        .await;
    s.log
        .wait_for("fixture saw the ping answer", |lines| {
            lines
                .iter()
                .any(|l| l.kind == MessageKind::Stderr && l.raw == "client answered s1 {}")
        })
        .await;
    let lines = s.log.0.lock().expect("log");
    assert!(asked(&lines, "s1", "ping"));
    assert!(asked(&lines, "s2", "sampling/createMessage"));
    assert_eq!(
        answered(&lines, "s1").expect("s1"),
        json!({"jsonrpc": "2.0", "id": "s1", "result": {}})
    );
    assert_eq!(answered(&lines, "s2").expect("s2")["error"]["code"], -32601);
}

#[tokio::test]
async fn ac15_e_input_required_is_not_answered() {
    let s = open(MODERN).await;
    let result = s
        .client
        .call(
            McpCallKind::Tool,
            "write_file",
            Some(json!({"path": "a.txt", "content": "x"})),
            CancellationToken::new(),
        )
        .await
        .expect("write_file");
    assert!(result.input_required);
    s.log
        .wait_for("mcp.input_required warning", |lines| {
            lines.iter().any(|l| l.raw.contains("mcp.input_required"))
        })
        .await;
    assert!(
        s.log
            .sent()
            .iter()
            .all(|m| !m.to_string().contains("inputResponses"))
    );
}

#[tokio::test]
async fn ac15_f_cancel_notifies_the_server_and_keeps_the_session() {
    let s = open(LEGACY).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let got = s
        .client
        .call(McpCallKind::Tool, "slow", Some(json!({})), cancel)
        .await;
    assert!(
        started.elapsed() <= Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(got.expect_err("cancelled").code(), "http.cancelled");

    let id = s.log.call_id("slow").await;
    s.log
        .wait_for("notifications/cancelled", |lines| {
            lines.iter().any(|l| {
                let m = l.rpc_json();
                l.is_sent()
                    && m["method"] == "notifications/cancelled"
                    && m["params"]["requestId"] == id
            })
        })
        .await;
    let shown = match &id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let stderr = format!("cancelled {shown}");
    s.log
        .wait_for(&stderr, |lines| {
            lines
                .iter()
                .any(|l| l.kind == MessageKind::Stderr && l.raw == stderr)
        })
        .await;

    let again = s
        .client
        .call(
            McpCallKind::Tool,
            "search_files",
            Some(json!({"pattern": "**/*.yaml"})),
            CancellationToken::new(),
        )
        .await
        .expect("call after cancel");
    assert!(!again.is_error);
}

#[tokio::test]
async fn ac15_g_request_timeout() {
    let (_child, transport, mut incoming) = node(MODERN);
    // Wait for the server to start so the handshake fits the 500 ms timeout.
    loop {
        match tokio::time::timeout(WAIT, incoming.recv()).await {
            Ok(Some(Incoming::Stderr(line))) if line == "files-mcp ready" => break,
            Ok(Some(_)) => {}
            _ => panic!("server did not start"),
        }
    }
    let (tx, _log) = Log::start();
    let (client, _) = Client::connect(transport, incoming, info(), tx, Duration::from_millis(500))
        .await
        .expect("connect");
    let got = client
        .call(
            McpCallKind::Tool,
            "slow",
            Some(json!({})),
            CancellationToken::new(),
        )
        .await;
    match got {
        Err(McpError::Timeout { method }) => assert_eq!(method, "tools/call"),
        other => panic!("{other:?}"),
    }
}

/// Answers `server/discover` as a modern server and records everything sent.
struct Scripted {
    replies: mpsc::Sender<Incoming>,
    sent: Arc<Mutex<Vec<Value>>>,
}

impl Transport for Scripted {
    async fn send(&mut self, msg: Value) -> Result<(), McpError> {
        let discover = msg["method"] == "server/discover";
        let id = msg["id"].clone();
        self.sent.lock().expect("sent").push(msg);
        if discover {
            let value = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "supportedVersions": [MODERN_VERSION],
                    "serverInfo": {"name": "files-mcp", "version": "1.0.0"},
                    "capabilities": {"tools": {}, "resources": {}, "prompts": {}}
                }
            });
            let raw = value.to_string();
            self.replies
                .send(Incoming::Message { value, raw })
                .await
                .expect("reply");
        }
        Ok(())
    }

    fn set_protocol(&mut self, _era: McpEra, _version: &str) {}

    async fn close(&mut self) {}
}

#[tokio::test]
async fn ac15_h_unknown_notification_is_logged_and_not_answered() {
    let (replies, incoming) = mpsc::channel(16);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let transport = Scripted {
        replies: replies.clone(),
        sent: Arc::clone(&sent),
    };
    let (tx, log) = Log::start();
    let (_client, _) = Client::connect(transport, incoming, info(), tx, WAIT)
        .await
        .expect("connect");
    let before = sent.lock().expect("sent").len();

    let value = json!({"jsonrpc": "2.0", "method": "notifications/foo", "params": {}});
    let raw = value.to_string();
    replies
        .send(Incoming::Message { value, raw })
        .await
        .expect("notify");
    log.wait_for("notifications/foo", |lines| {
        lines
            .iter()
            .any(|l| l.is_received() && l.rpc_json()["method"] == "notifications/foo")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent.lock().expect("sent").len(), before);
}
