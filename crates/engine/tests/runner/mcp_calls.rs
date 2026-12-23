//! Listing and calling tools, resources and prompts on MCP sessions through the engine
//! (`mcp_list`, `mcp_call`, `mcp_once`): arguments parsed after templates, server
//! notifications and requests, input-required results, cancel and timeout.

use std::fs;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, EngineError};
use sendrook_model::{
    Id, McpCall, McpCallKind, McpCallResult, McpEntry, MessageDir, MessageKind, SendContext,
    SessionMessage,
};
use serde_json::{Value, json};

use crate::grpc_services::rpc_fx::*;

pub fn call(kind: McpCallKind, name: &str, arguments: &str) -> McpCall {
    McpCall {
        kind,
        name: name.into(),
        arguments: arguments.into(),
    }
}

async fn ready(fx: &Rpc, tab: &str, id: Id) -> Live {
    let mut live = fx.live(tab, id).await;
    live.ready().await;
    live
}

/// Upper bound of one list or call: above the 60 s the client itself waits for an
/// answer, so a wait that never ends fails the test.
const CALL_MAX: Duration = Duration::from_secs(90);

async fn list(fx: &Rpc, tab: &str, kind: McpCallKind) -> Vec<McpEntry> {
    tokio::time::timeout(CALL_MAX, fx.engine.mcp_list(tab, kind))
        .await
        .expect("mcp_list hangs")
        .unwrap_or_else(|e| panic!("mcp_list failed: {} {:?}", e.code(), e.args()))
}

async fn run(fx: &Rpc, tab: &str, c: McpCall) -> Result<McpCallResult, EngineError> {
    let ctx = SendContext::default();
    let calling = fx.engine.mcp_call(tab, c, &ctx, CancellationToken::new());
    tokio::time::timeout(CALL_MAX, calling)
        .await
        .expect("mcp_call hangs")
}

fn named<'a>(entries: &'a [McpEntry], name: &str) -> &'a McpEntry {
    entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name} in {entries:?}"))
}

fn is_rpc(m: &SessionMessage, dir: MessageDir) -> bool {
    m.kind == MessageKind::Rpc && m.dir == dir
}

fn rpc_method(m: &SessionMessage) -> Option<&str> {
    m.rpc.as_ref()?.method.as_deref()
}

fn rpc_id(m: &SessionMessage) -> Option<&str> {
    m.rpc.as_ref()?.id.as_deref()
}

/// Client warnings read so far: `info` messages whose text is JSON
/// `{"warning": <code>, "args": {..}}`.
fn warnings(live: &Live, fx: &Rpc) -> Vec<Value> {
    live.messages()
        .into_iter()
        .filter(|m| m.dir == MessageDir::Info)
        .filter_map(|m| {
            let text = fx.engine.session_message(&live.tab, m.seq).ok()?.data;
            serde_json::from_str::<Value>(&text).ok()
        })
        .filter(|v| v.get("warning").is_some())
        .collect()
}

// ---------------------------------------------------------------- lists

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_b_tools_over_two_pages_with_schema_and_hints() {
    // Over HTTP this time: the same list as on stdio.
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.remote_tools).await;
    let tools = list(&fx, "t", McpCallKind::Tool).await;
    assert_eq!(tools.len(), 6, "{tools:?}");
    live.drain(Duration::from_millis(200)).await;
    let lists: Vec<Value> = live
        .rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .map(|(_, v)| v)
        .filter(|v| v["method"] == "tools/list")
        .collect();
    assert_eq!(lists.len(), 2, "{lists:?}");
    assert_eq!(lists[1]["params"]["cursor"], "p2");

    let schema: Value = serde_json::from_str(
        named(&tools, "search_files")
            .schema_json
            .as_deref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        schema,
        json!({"type":"object","properties":{"pattern":{"type":"string"},"contains":{"type":"string"},"limit":{"type":"integer","default":20}},"required":["pattern"]})
    );
    assert!(named(&tools, "write_file").destructive);
    assert!(named(&tools, "read_file").read_only);
    for t in tools.iter().filter(|t| t.name != "write_file") {
        assert!(!t.destructive, "{}", t.name);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_resources_and_prompts() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let resources = list(&fx, "t", McpCallKind::Resource).await;
    assert_eq!(resources.len(), 3, "{resources:?}");
    for r in &resources {
        assert!(r.uri.is_some() && r.mime_type.is_some(), "{r:?}");
    }
    let prompts = list(&fx, "t", McpCallKind::Prompt).await;
    assert_eq!(prompts.len(), 2, "{prompts:?}");
    let schema: Value =
        serde_json::from_str(named(&prompts, "summarize").schema_json.as_deref().unwrap()).unwrap();
    assert!(
        schema["required"]
            .as_array()
            .is_some_and(|r| r.contains(&json!("topic"))),
        "{schema}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_k_endless_pages_stop_at_the_list_cap_with_a_warning() {
    let fx = rpc().await;
    fx.set_command(
        fx.ids.local_tools,
        &stdio_command("--era legacy --endless-pages"),
    )
    .await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
    let tools = list(&fx, "t", McpCallKind::Tool).await;
    assert_eq!(tools.len(), sendrook_mcp::client::LIST_CAP);
    assert_eq!(tools.len(), 1000);
    live.drain(Duration::from_millis(300)).await;
    let warnings = warnings(&live, &fx);
    assert!(
        warnings
            .iter()
            .any(|w| w["warning"] == "mcp.list_truncated" && w["args"]["kind"] == "tool"),
        "{warnings:?}"
    );
}

// ---------------------------------------------------------------- calls

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_e_tool_result_and_tool_error_result() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(&fx, "t", search_call()).await.unwrap();
    assert!(!r.is_error);
    assert!(!r.input_required);
    assert!(
        r.result_json.contains("environments/dev.env.yaml"),
        "{}",
        r.result_json
    );
    assert!(r.elapsed_ms > 0);

    let r = run(
        &fx,
        "t",
        call(McpCallKind::Tool, "search_files", r#"{"pattern": ""}"#),
    )
    .await
    .unwrap();
    assert!(r.is_error, "{}", r.result_json);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_g_resource_read_and_prompt_with_an_interpolated_argument() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.modern_tools).await;
    let r = run(
        &fx,
        "t",
        call(McpCallKind::Resource, "file:///fixtures/readme.md", ""),
    )
    .await
    .unwrap();
    assert!(r.result_json.contains("# Fixtures"), "{}", r.result_json);

    let r = run(
        &fx,
        "t",
        call(McpCallKind::Prompt, "summarize", r#"{"topic": "{{who}}"}"#),
    )
    .await
    .unwrap();
    assert!(
        r.result_json.contains("Summarize Sendrook"),
        "{}",
        r.result_json
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_h_unknown_tool_is_an_rpc_error() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let (code, args) = err_of(run(&fx, "t", call(McpCallKind::Tool, "nope", "")).await);
    assert_eq!(code, "mcp.rpc_error");
    assert_eq!(args.get("code").map(String::as_str), Some("-32602"));
    assert_eq!(
        args.get("message").map(String::as_str),
        Some("Unknown tool")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_i_truncated_json_arguments_invalid_with_line_and_column() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
    let (code, args) = err_of(
        run(
            &fx,
            "t",
            call(McpCallKind::Tool, "search_files", r#"{"pattern":"#),
        )
        .await,
    );
    assert_eq!(code, "mcp.arguments_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert!(args.contains_key("column"), "{args:?}");
    // The engine refuses before the server: no `tools/call` went out.
    live.drain(Duration::from_millis(200)).await;
    assert!(
        !live
            .messages()
            .iter()
            .any(|m| is_rpc(m, MessageDir::Sent) && rpc_method(m) == Some("tools/call")),
        "{:?}",
        live.messages()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_i_arguments_are_parsed_after_templates() {
    // `McpCall.arguments` is interpolated before the JSON parse;
    // a parse error after interpolation is `mcp.arguments_invalid {line, column}`.
    // `{{searchArgs}}` is not JSON as written; interpolated, it is the search object.
    let fx = rpc_with(|ws, _| {
        let vars = &mut ws.environments[0].variables;
        vars.push(var("searchArgs", r#"{"pattern": "**/*.yaml"}"#));
        vars.push(var("broken", r#"{"pattern":"#));
    })
    .await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(
        &fx,
        "t",
        call(McpCallKind::Tool, "search_files", "{{searchArgs}}"),
    )
    .await
    .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    assert!(!r.is_error, "{}", r.result_json);
    assert!(r.result_json.contains("environments/dev.env.yaml"));

    // Valid template text, broken JSON once interpolated.
    let (code, args) = err_of(
        run(
            &fx,
            "t",
            call(McpCallKind::Tool, "search_files", "{{broken}}"),
        )
        .await,
    );
    assert_eq!(code, "mcp.arguments_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert!(args.contains_key("column"), "{args:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_j_no_session_is_not_open_grpc_session_is_unsupported() {
    let fx = rpc().await;
    let (code, _) = err_of(fx.engine.mcp_list("none", McpCallKind::Tool).await);
    assert_eq!(code, "session.not_open");
    let (code, _) = err_of(run(&fx, "none", search_call()).await);
    assert_eq!(code, "session.not_open");

    let _chat = fx.live("g", fx.ids.chat).await;
    let (code, _) = err_of(fx.engine.mcp_list("g", McpCallKind::Tool).await);
    assert_eq!(code, "send.kind_unsupported");
    let (code, _) = err_of(run(&fx, "g", search_call()).await);
    assert_eq!(code, "send.kind_unsupported");
}

/// A request without `call` run once (`mcp_once`) is `mcp.call_missing`.
#[tokio::test(flavor = "multi_thread")]
async fn mcp_once_runs_the_saved_call_and_reports_the_server() {
    let fx = rpc_with(|ws, ids| mcp_mut(ws, ids.remote_tools).call = None).await;
    let once = fx
        .engine
        .mcp_once(
            fx.ids.local_tools,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    assert_eq!(once.server.name, "files-mcp");
    assert_eq!(once.call.name, "search_files");
    assert!(!once.result.is_error);
    assert!(
        once.result
            .result_json
            .contains("environments/dev.env.yaml")
    );

    // No saved call: `mcp.call_missing`.
    let (code, _) = err_of(
        fx.engine
            .mcp_once(
                fx.ids.remote_tools,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await,
    );
    assert_eq!(code, "mcp.call_missing");
}

// ---------------------------------------------------------------- server traffic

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
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
    let ctx = SendContext::default();
    let (result, log) = tokio::join!(
        fx.engine.mcp_call(
            "t",
            call(McpCallKind::Tool, "slow", ""),
            &ctx,
            CancellationToken::new()
        ),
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

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_http_sse_result_is_the_same_as_json_with_progress() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.remote_tools).await;
    let r = run(&fx, "t", search_call()).await.unwrap();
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
async fn ac15_c_stdio_server_ping_answered_sampling_refused() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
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
async fn ac15_d_http_legacy_ping_answered_by_a_post() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.legacy_remote).await;
    list(&fx, "t", McpCallKind::Tool).await;
    let mcp = &fx.mcp;
    eventually(
        || {
            mcp.requests().iter().any(|r| {
                r.method == "POST"
                    && serde_json::from_str::<Value>(&r.body).ok()
                        == Some(json!({"jsonrpc": "2.0", "id": "h1", "result": {}}))
            })
        },
        "the ping answer",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_input_required_is_a_result_with_a_warning_and_no_answer() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.modern_tools).await;
    let r = run(
        &fx,
        "t",
        call(
            McpCallKind::Tool,
            "write_file",
            r#"{"path": "a.txt", "text": "x"}"#,
        ),
    )
    .await
    .unwrap();
    assert!(r.input_required);
    live.drain(Duration::from_millis(300)).await;
    let warnings = warnings(&live, &fx);
    assert!(
        warnings
            .iter()
            .any(|w| w["warning"] == "mcp.input_required"),
        "{warnings:?}"
    );
    for (_, v) in live.rpc_lines(&fx.engine, MessageDir::Sent) {
        assert!(!v.to_string().contains("inputResponses"), "{v}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_cancel_notifies_the_server_and_keeps_the_session() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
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

    let again = run(&fx, "t", search_call()).await.unwrap();
    assert!(!again.is_error);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_timeout_names_the_method() {
    let fx = rpc().await;
    fx.set_timeout(fx.ids.local_tools, 500).await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let (code, args) = err_of(run(&fx, "t", call(McpCallKind::Tool, "slow", "")).await);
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
async fn ac15_h_unknown_notification_logged_and_not_answered() {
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
    list(&fx, "t", McpCallKind::Tool).await;
    live.drain(Duration::from_millis(200)).await;
    let after: Vec<SessionMessage> = live
        .messages()
        .into_iter()
        .filter(|m| is_rpc(m, MessageDir::Sent) && m.seq > foo.seq)
        .collect();
    let first = after.first().expect("the tools/list request");
    assert_eq!(rpc_method(first), Some("tools/list"), "{after:?}");
}
