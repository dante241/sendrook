//! AC-14: listing and calling tools, resources and prompts on an MCP session.

use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_model::{McpCall, McpCallKind, McpCallResult, McpEntry, MessageDir, SendContext};
use serde_json::{Value, json};

use super::support::*;

async fn ready(fx: &Rpc, tab: &str, id: sendrook_model::Id) -> Live {
    let mut live = fx.live(tab, id).await;
    live.ready().await;
    live
}

async fn list(fx: &Rpc, kind: McpCallKind) -> Vec<McpEntry> {
    fx.engine
        .mcp_list("t", kind)
        .await
        .unwrap_or_else(|e| panic!("mcp_list failed: {} {:?}", e.code(), e.args()))
}

pub fn call(kind: McpCallKind, name: &str, arguments: &str) -> McpCall {
    McpCall {
        kind,
        name: name.into(),
        arguments: arguments.into(),
    }
}

async fn run(fx: &Rpc, c: McpCall) -> Result<McpCallResult, sendrook_engine::EngineError> {
    fx.engine
        .mcp_call("t", c, &SendContext::default(), CancellationToken::new())
        .await
}

fn named<'a>(entries: &'a [McpEntry], name: &str) -> &'a McpEntry {
    entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_tools_over_two_pages() {
    let fx = rpc().await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
    let tools = list(&fx, McpCallKind::Tool).await;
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
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_schema_and_annotations() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let tools = list(&fx, McpCallKind::Tool).await;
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
    let resources = list(&fx, McpCallKind::Resource).await;
    assert_eq!(resources.len(), 3);
    for r in &resources {
        assert!(r.uri.is_some() && r.mime_type.is_some(), "{r:?}");
    }
    let prompts = list(&fx, McpCallKind::Prompt).await;
    assert_eq!(prompts.len(), 2);
    let schema: Value =
        serde_json::from_str(named(&prompts, "summarize").schema_json.as_deref().unwrap()).unwrap();
    assert!(
        schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("topic")),
        "{schema}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_call_search_files() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(&fx, search_call()).await.unwrap();
    assert!(!r.is_error);
    assert!(
        r.result_json.contains("environments/dev.env.yaml"),
        "{}",
        r.result_json
    );
    assert!(r.elapsed_ms > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_tool_error_is_a_result() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(
        &fx,
        call(McpCallKind::Tool, "search_files", r#"{"pattern": ""}"#),
    )
    .await
    .unwrap();
    assert!(r.is_error);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_read_resource() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(
        &fx,
        call(McpCallKind::Resource, "file:///fixtures/readme.md", ""),
    )
    .await
    .unwrap();
    assert!(r.result_json.contains("# Fixtures"), "{}", r.result_json);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_get_prompt_with_interpolated_argument() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let r = run(
        &fx,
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
async fn ac14_h_unknown_tool_rpc_error() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let (code, args) = err_of(run(&fx, call(McpCallKind::Tool, "nope", "")).await);
    assert_eq!(code, "mcp.rpc_error");
    assert_eq!(args.get("code").map(String::as_str), Some("-32602"));
    assert_eq!(
        args.get("message").map(String::as_str),
        Some("Unknown tool")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_i_invalid_arguments() {
    let fx = rpc().await;
    let _live = ready(&fx, "t", fx.ids.local_tools).await;
    let (code, args) = err_of(
        run(
            &fx,
            call(McpCallKind::Tool, "search_files", r#"{"pattern":"#),
        )
        .await,
    );
    assert_eq!(code, "mcp.arguments_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert!(args.contains_key("column"), "{args:?}");
    let (code, _) = err_of(run(&fx, call(McpCallKind::Tool, "search_files", "[1]")).await);
    assert_eq!(code, "mcp.arguments_invalid");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_j_no_session_or_grpc_session() {
    let fx = rpc().await;
    let (code, _) = err_of(fx.engine.mcp_list("none", McpCallKind::Tool).await);
    assert_eq!(code, "session.not_open");
    let (code, _) = err_of(
        fx.engine
            .mcp_call(
                "none",
                search_call(),
                &SendContext::default(),
                CancellationToken::new(),
            )
            .await,
    );
    assert_eq!(code, "session.not_open");

    let _chat = fx.live("g", fx.ids.chat).await;
    let (code, _) = err_of(fx.engine.mcp_list("g", McpCallKind::Tool).await);
    assert_eq!(code, "send.kind_unsupported");
    let (code, _) = err_of(
        fx.engine
            .mcp_call(
                "g",
                search_call(),
                &SendContext::default(),
                CancellationToken::new(),
            )
            .await,
    );
    assert_eq!(code, "send.kind_unsupported");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_k_endless_pages_stop_at_list_cap() {
    let fx = rpc().await;
    fx.set_command(
        fx.ids.local_tools,
        &stdio_command("--era legacy --endless-pages"),
    )
    .await;
    let mut live = ready(&fx, "t", fx.ids.local_tools).await;
    let tools = tokio::time::timeout(Duration::from_secs(60), list(&fx, McpCallKind::Tool))
        .await
        .expect("mcp_list hangs");
    assert_eq!(tools.len(), 1000);
    live.drain(Duration::from_millis(300)).await;
    assert!(
        live.messages()
            .iter()
            .any(|m| m.preview.contains("mcp.list_truncated") && m.preview.contains("tool")),
        "no mcp.list_truncated warning in the log"
    );
}
