//! The Streamable HTTP transport, driven by the client against the HTTP fixture.
#![cfg(feature = "fixture")]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_http::SendOptions;
use sendrook_model::{
    McpCallKind, McpEra, McpServerInfo, MessageDir, MessageKind, RequestSettings, ResolvedBody,
    ResolvedRequest,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::HttpTransport;
use crate::client::{Client, ClientInfo, LogLine};
use crate::error::McpError;
use crate::fixture::{HttpFixture, RecordedHttp, http};

const WAIT: Duration = Duration::from_secs(10);

fn info() -> ClientInfo {
    ClientInfo {
        name: "Sendrook".to_owned(),
        version: "0.1.0".to_owned(),
    }
}

/// A `POST` to `url` with nothing else set.
fn base(url: String) -> ResolvedRequest {
    ResolvedRequest {
        method: "POST".to_owned(),
        url,
        params: Vec::new(),
        headers: Vec::new(),
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

/// Every `LogLine` the client sent, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<LogLine>>>);

impl Log {
    fn start() -> (mpsc::Sender<LogLine>, Log) {
        let (tx, mut rx) = mpsc::channel::<LogLine>(256);
        let log = Log::default();
        let sink = log.clone();
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                sink.0.lock().expect("log").push(line);
            }
        });
        (tx, log)
    }
}

async fn connect(
    fixture: &HttpFixture,
    path: &str,
) -> (Result<(Client, McpServerInfo), McpError>, Log) {
    let (transport, incoming) = HttpTransport::new(
        base(format!("{}{path}", fixture.base_url)),
        SendOptions::default(),
    );
    let (tx, log) = Log::start();
    let connected = Client::connect(transport, incoming, info(), tx, WAIT).await;
    (connected, log)
}

async fn open(fixture: &HttpFixture, path: &str) -> (Client, McpServerInfo, Log) {
    let (connected, log) = connect(fixture, path).await;
    let (client, server) = connected.unwrap_or_else(|e| panic!("connect {path}: {e}"));
    (client, server, log)
}

fn body(request: &RecordedHttp) -> Value {
    serde_json::from_str(&request.body).unwrap_or(Value::Null)
}

fn is_method(request: &RecordedHttp, method: &str) -> bool {
    request.method == "POST" && body(request)["method"] == method
}

/// Waits until a recorded request satisfies `found`.
async fn wait_request(
    fixture: &HttpFixture,
    what: &str,
    found: impl Fn(&RecordedHttp) -> bool,
) -> RecordedHttp {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(request) = fixture.requests().into_iter().find(|r| found(r)) {
            return request;
        }
        assert!(Instant::now() < deadline, "not received: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn ac13_c_modern_tools_call_sends_mcp_headers() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/mcp").await;
    client
        .call(
            McpCallKind::Tool,
            "search_files",
            Some(json!({"pattern": "*"})),
            CancellationToken::new(),
        )
        .await
        .expect("call");
    let call = wait_request(&fixture, "tools/call", |r| is_method(r, "tools/call")).await;
    assert_eq!(call.header("MCP-Protocol-Version"), Some("2026-07-28"));
    assert_eq!(call.header("Mcp-Method"), Some("tools/call"));
    assert_eq!(call.header("Mcp-Name"), Some("search_files"));
    assert_eq!(
        call.header("Accept"),
        Some("application/json, text/event-stream")
    );
}

#[tokio::test]
async fn ac13_e_legacy_probe_400_initializes_and_carries_session() {
    let fixture = http();
    let (client, server, _log) = open(&fixture, "/legacy").await;
    assert_eq!(server.era, McpEra::Legacy);
    client.list(McpCallKind::Tool).await.expect("list");
    let posts: Vec<RecordedHttp> = fixture
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();
    assert!(is_method(&posts[0], "server/discover"));
    assert!(is_method(&posts[1], "initialize"));
    let after = &posts[2..];
    assert!(after.iter().any(|r| is_method(r, "tools/list")));
    for request in after {
        assert_eq!(request.header("Mcp-Session-Id"), Some("s-1"), "{request:?}");
        assert_eq!(
            request.header("MCP-Protocol-Version"),
            Some("2025-11-25"),
            "{request:?}"
        );
    }
}

#[tokio::test]
async fn ac13_f_expired_session_initializes_once_more_and_resends() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/legacy-expire").await;
    client
        .list(McpCallKind::Tool)
        .await
        .expect("list after expiry");
    let posts: Vec<RecordedHttp> = fixture
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();
    let inits: Vec<usize> = posts
        .iter()
        .enumerate()
        .filter(|(_, r)| is_method(r, "initialize"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(inits.len(), 2, "initialize exactly once more");
    assert!(
        posts[inits[1]..]
            .iter()
            .any(|r| is_method(r, "tools/list") && r.header("Mcp-Session-Id") == Some("s-2"))
    );
}

#[tokio::test]
async fn ac13_g_close_deletes_the_legacy_session() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/legacy").await;
    client.close().await;
    let delete = wait_request(&fixture, "DELETE /legacy", |r| {
        r.method == "DELETE" && r.path == "/legacy"
    })
    .await;
    assert_eq!(delete.header("Mcp-Session-Id"), Some("s-1"));
}

#[tokio::test]
async fn ac13_i_http_401_fails_with_http_status() {
    let fixture = http();
    let (connected, _log) = connect(&fixture, "/mcp-401").await;
    let error = connected.expect_err("401 must fail");
    assert_eq!(error.code(), "mcp.http_status");
    assert_eq!(error.args().get("status").map(String::as_str), Some("401"));
}

#[tokio::test]
async fn ac15_b_sse_result_is_like_json_and_progress_is_logged() {
    let fixture = http();
    let (client, _server, log) = open(&fixture, "/mcp").await;
    let result = client
        .call(
            McpCallKind::Tool,
            "search_files",
            Some(json!({"pattern": "*"})),
            CancellationToken::new(),
        )
        .await
        .expect("call");
    assert!(!result.is_error);
    assert!(!result.input_required);
    let parsed: Value = serde_json::from_str(&result.result_json).expect("result_json is JSON");
    assert_eq!(parsed["isError"], false);
    assert!(
        parsed["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("environments/dev.env.yaml")),
        "{parsed}"
    );
    let lines = log.0.lock().expect("log");
    assert!(lines.iter().any(|l| l.dir == MessageDir::Received
        && l.kind == MessageKind::Rpc
        && l.rpc.as_ref().and_then(|rpc| rpc.method.as_deref()) == Some("notifications/progress")));
}

#[tokio::test]
async fn ac15_d_legacy_ping_on_sse_is_answered_by_post() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/legacy").await;
    client.list(McpCallKind::Tool).await.expect("list");
    let pong = json!({"jsonrpc": "2.0", "id": "h1", "result": {}});
    wait_request(&fixture, "ping answer", |r| {
        r.method == "POST" && r.path == "/legacy" && body(r) == pong
    })
    .await;
}

/// `client` calling tool `name` with no arguments.
async fn call_tool(
    client: &Client,
    name: &str,
    cancel: CancellationToken,
) -> Result<sendrook_model::McpCallResult, McpError> {
    client.call(McpCallKind::Tool, name, None, cancel).await
}

#[tokio::test]
async fn cancel_ends_a_call_whose_json_answer_has_not_started() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/mcp").await;
    let cancel = CancellationToken::new();
    let fire = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        fire.cancel();
    });
    let started = Instant::now();
    let called = call_tool(&client, "slow_json", cancel).await;
    assert!(
        matches!(
            called,
            Err(McpError::Http(sendrook_http::HttpError::Cancelled))
        ),
        "{called:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    wait_request(&fixture, "the cancel notification", |r| {
        is_method(r, "notifications/cancelled")
    })
    .await;
}

#[tokio::test]
async fn the_timeout_bounds_a_call_whose_json_answer_has_not_started() {
    let fixture = http();
    let (transport, incoming) = HttpTransport::new(
        base(format!("{}/mcp", fixture.base_url)),
        SendOptions::default(),
    );
    let (tx, _log) = Log::start();
    let timeout = Duration::from_millis(300);
    let (client, _) = Client::connect(transport, incoming, info(), tx, timeout)
        .await
        .expect("connect");
    let started = Instant::now();
    let called = call_tool(&client, "slow_json", CancellationToken::new()).await;
    match called {
        Err(McpError::Timeout { method }) => assert_eq!(method, "tools/call"),
        other => panic!("{other:?}"),
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_list_is_answered_while_a_json_call_is_still_running() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/mcp").await;
    let client = Arc::new(client);
    let calling = Arc::clone(&client);
    let slow =
        tokio::spawn(
            async move { call_tool(&calling, "slow_json", CancellationToken::new()).await },
        );
    wait_request(&fixture, "the slow call", |r| is_method(r, "tools/call")).await;
    let started = Instant::now();
    tokio::time::timeout(Duration::from_secs(2), client.list(McpCallKind::Tool))
        .await
        .expect("the list waits behind the call")
        .expect("list");
    assert!(started.elapsed() < Duration::from_secs(2));
    slow.abort();
}

#[tokio::test]
async fn close_fails_a_call_still_waiting_for_its_stream() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/mcp").await;
    let client = Arc::new(client);
    let calling = Arc::clone(&client);
    let slow =
        tokio::spawn(async move { call_tool(&calling, "slow", CancellationToken::new()).await });
    wait_request(&fixture, "the slow call", |r| is_method(r, "tools/call")).await;
    client.close().await;
    let called = tokio::time::timeout(Duration::from_secs(1), slow)
        .await
        .expect("the call ends once the session closed")
        .unwrap();
    assert!(
        matches!(
            called,
            Err(McpError::Http(sendrook_http::HttpError::Cancelled))
        ),
        "{called:?}"
    );
}

#[tokio::test]
async fn an_answer_above_16_mib_fails_with_message_too_large() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/mcp").await;
    let called = call_tool(&client, "huge", CancellationToken::new()).await;
    match called {
        Err(e @ McpError::MessageTooLarge { .. }) => {
            assert_eq!(e.code(), "mcp.message_too_large");
            let args = e.args();
            assert_eq!(args["max"], (16 * 1024 * 1024).to_string());
            assert!(args["bytes"].parse::<u64>().unwrap() > 16 * 1024 * 1024);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn endless_empty_pages_end_the_list_with_a_warning() {
    let fixture = http();
    let (client, _server, log) = open(&fixture, "/mcp-empty-pages").await;
    let listed = tokio::time::timeout(WAIT, client.list(McpCallKind::Tool))
        .await
        .expect("the list ends")
        .expect("list");
    assert!(listed.is_empty());
    let deadline = Instant::now() + WAIT;
    while !log.0.lock().unwrap().iter().any(|line| {
        serde_json::from_str::<Value>(&line.raw)
            .is_ok_and(|v| v["warning"] == "mcp.list_truncated" && v["args"]["kind"] == "tool")
    }) {
        assert!(Instant::now() < deadline, "no mcp.list_truncated warning");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn an_error_on_the_answer_to_a_ping_fails_no_request() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/legacy-ping-400").await;
    let listed = client.list(McpCallKind::Tool).await;
    assert!(listed.is_ok(), "{listed:?}");
    wait_request(&fixture, "the answer to the ping", |r| {
        body(r)["id"] == "h1" && body(r).get("method").is_none()
    })
    .await;
}

#[tokio::test]
async fn a_session_expired_on_a_notification_is_renewed_before_the_next_request() {
    let fixture = http();
    let (client, _server, _log) = open(&fixture, "/legacy-expire-notify").await;
    client.list(McpCallKind::Tool).await.expect("list");
    let list = wait_request(&fixture, "tools/list", |r| is_method(r, "tools/list")).await;
    assert_eq!(list.header("Mcp-Session-Id"), Some("s-2"));
}
