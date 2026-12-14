//! AC-15: notifications, server requests, MRTR, cancel and timeout on MCP sessions.

use std::fs;
use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_mcp::fixture::RecordedHttp;
use sendrook_model::{McpCallKind, MessageDir, MessageKind, SendContext, SessionMessage};
use serde_json::{Value, json};

use super::mcp_calls::call;
use super::support::*;

fn is_rpc(m: &SessionMessage, dir: MessageDir) -> bool {
    m.kind == MessageKind::Rpc && m.dir == dir
}

fn rpc_method(m: &SessionMessage) -> Option<&str> {
    m.rpc.as_ref()?.method.as_deref()
}

fn rpc_id(m: &SessionMessage) -> Option<&str> {
    m.rpc.as_ref()?.id.as_deref()
}

/// Reads events until the received answer to the sent `tools/call`; returns the messages
/// read meanwhile.
async fn until_call_answered(live: &mut Live) -> Vec<SessionMessage> {
    let mut id: Option<String> = None;
    let mut out = vec![];
    loop {
        let m = live.message(|_| true).await;
        out.push(m.clone());
        if is_rpc(&m, MessageDir::Sent) && rpc_method(&m) == Some("tools/call") {
            id = rpc_id(&m).map(str::to_owned);
        }
        if is_rpc(&m, MessageDir::Received)
            && rpc_method(&m).is_none()
            && id.is_some()
            && rpc_id(&m) == id.as_deref()
        {
            return out;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_progress_logged_before_the_result() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let slow = call(McpCallKind::Tool, "slow", "");
    let ctx = SendContext::default();
    let (result, log) = tokio::join!(
        fx.engine
            .mcp_call("t", slow, &ctx, CancellationToken::new()),
        until_call_answered(&mut live)
    );
    result.unwrap();
    let progress = log
        .iter()
        .position(|m| {
            is_rpc(m, MessageDir::Received) && rpc_method(m) == Some("notifications/progress")
        })
        .expect("a progress notification");
    assert!(progress < log.len() - 1);
}

fn body(r: &RecordedHttp) -> Value {
    serde_json::from_str(&r.body).unwrap_or(Value::Null)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_http_sse_result_same_as_json() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    live.ready().await;
    let r = fx
        .engine
        .mcp_call(
            "t",
            search_call(),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(!r.is_error);
    assert!(
        r.result_json.contains("environments/dev.env.yaml"),
        "{}",
        r.result_json
    );
    live.drain(Duration::from_millis(200)).await;
    assert!(live.messages().iter().any(|m| {
        is_rpc(m, MessageDir::Received) && rpc_method(m) == Some("notifications/progress")
    }));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_stdio_server_requests_answered() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    live.message(|m| m.kind == MessageKind::Stderr && m.preview.starts_with("client answered s2"))
        .await;
    let received = live.rpc_lines(&fx.engine, MessageDir::Received);
    assert!(
        received
            .iter()
            .any(|(_, v)| v["method"] == "ping" && v["id"] == "s1")
    );
    assert!(
        received
            .iter()
            .any(|(_, v)| v["method"] == "sampling/createMessage" && v["id"] == "s2")
    );
    let sent = live.rpc_lines(&fx.engine, MessageDir::Sent);
    let s1 = sent.iter().find(|(_, v)| v["id"] == "s1").unwrap();
    assert_eq!(s1.1, json!({"jsonrpc": "2.0", "id": "s1", "result": {}}));
    let s2 = sent.iter().find(|(_, v)| v["id"] == "s2").unwrap();
    assert_eq!(s2.1["error"]["code"], -32601);
    assert!(live.messages().iter().any(|m| {
        m.kind == MessageKind::Stderr && m.preview.starts_with("client answered s1 {}")
    }));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_http_legacy_ping_answered_by_post() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.legacy_remote).await;
    live.ready().await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    let mcp = &fx.mcp;
    eventually(
        || {
            mcp.requests().iter().any(|r| {
                r.method == "POST" && body(r) == json!({"jsonrpc": "2.0", "id": "h1", "result": {}})
            })
        },
        "the ping answer",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_input_required_not_answered() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.modern_tools).await;
    live.ready().await;
    let r = fx
        .engine
        .mcp_call(
            "t",
            call(
                McpCallKind::Tool,
                "write_file",
                r#"{"path": "a.txt", "text": "x"}"#,
            ),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(r.input_required);
    live.drain(Duration::from_millis(300)).await;
    assert!(
        live.messages()
            .iter()
            .any(|m| m.preview.contains("mcp.input_required"))
    );
    for (_, v) in live.rpc_lines(&fx.engine, MessageDir::Sent) {
        assert!(!v.to_string().contains("inputResponses"), "{v}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_cancel_sends_cancelled_and_keeps_the_session() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let ctx = SendContext::default();
    let (result, at) = tokio::join!(
        fx.engine
            .mcp_call("t", call(McpCallKind::Tool, "slow", ""), &ctx, token),
        async {
            live.message(|m| rpc_method(m) == Some("notifications/progress"))
                .await;
            let at = Instant::now();
            cancel.cancel();
            at
        }
    );
    assert!(at.elapsed() <= CANCEL_MAX, "{:?}", at.elapsed());
    assert_eq!(err_of(result).0, "http.cancelled");
    live.message(|m| m.kind == MessageKind::Stderr && m.preview.starts_with("cancelled "))
        .await;
    let sent = live.rpc_lines(&fx.engine, MessageDir::Sent);
    let call_id = sent
        .iter()
        .find(|(_, v)| v["method"] == "tools/call")
        .unwrap()
        .1["id"]
        .clone();
    let cancelled = sent
        .iter()
        .find(|(_, v)| v["method"] == "notifications/cancelled")
        .expect("notifications/cancelled");
    assert_eq!(cancelled.1["params"]["requestId"], call_id);

    let again = fx
        .engine
        .mcp_call(
            "t",
            search_call(),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(!again.is_error);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_timeout_names_the_method() {
    let fx = rpc().await;
    fx.set_timeout(fx.ids.local_tools, 500).await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    let (code, args) = err_of(
        fx.engine
            .mcp_call(
                "t",
                call(McpCallKind::Tool, "slow", ""),
                &SendContext::default(),
                CancellationToken::new(),
            )
            .await,
    );
    assert_eq!(code, "mcp.timeout");
    assert_eq!(args.get("method").map(String::as_str), Some("tools/call"));
}

/// A legacy stdio server that sends `notifications/foo` after `notifications/initialized`.
const FOO_SERVER: &str = r#"import { createInterface } from "node:readline";
const send = (m) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...m }) + "\n");
createInterface({ input: process.stdin }).on("line", (line) => {
  const m = JSON.parse(line);
  if (m.id === undefined) {
    if (m.method === "notifications/initialized") send({ method: "notifications/foo", params: {} });
    return;
  }
  if (m.method === "initialize") {
    send({ id: m.id, result: { protocolVersion: "2025-11-25", serverInfo: { name: "foo", version: "1" }, capabilities: { tools: {} } } });
  } else if (m.method === "tools/list") {
    send({ id: m.id, result: { tools: [] } });
  } else {
    send({ id: m.id, error: { code: -32601, message: "Method not found" } });
  }
});
"#;

#[tokio::test(flavor = "multi_thread")]
async fn ac15_h_unknown_notification_logged_not_answered() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("foo.mjs");
    fs::write(&script, FOO_SERVER).unwrap();
    let fx = rpc().await;
    fx.set_command(
        fx.ids.local_tools,
        &format!("node \"{}\"", script.display()),
    )
    .await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    let foo = live
        .message(|m| is_rpc(m, MessageDir::Received) && rpc_method(m) == Some("notifications/foo"))
        .await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    live.drain(Duration::from_millis(200)).await;
    let after: Vec<SessionMessage> = live
        .messages()
        .into_iter()
        .filter(|m| is_rpc(m, MessageDir::Sent) && m.seq > foo.seq)
        .collect();
    let first = after.first().expect("the tools/list request");
    assert_eq!(rpc_method(first), Some("tools/list"), "{after:?}");
}
