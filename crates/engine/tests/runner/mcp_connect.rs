//! Connecting MCP sessions through the engine: the modern `server/discover` probe, the
//! legacy `initialize` fallback, HTTP session headers, `Ready` and connect failures.

use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_mcp::fixture::RecordedHttp;
use sendrook_model::{McpCallKind, McpEra, MessageDir, SendContext, SessionEvent};
use serde_json::{Value, json};

use crate::grpc_services::rpc_fx::*;

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

fn body(r: &RecordedHttp) -> Value {
    serde_json::from_str(&r.body).unwrap_or(Value::Null)
}

fn posts_to(fx: &Rpc, path: &str) -> Vec<RecordedHttp> {
    fx.mcp
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST" && r.path == path)
        .collect()
}

/// Sent JSON-RPC requests (lines with both `method` and `id`), in order.
fn sent_requests(live: &Live, fx: &Rpc) -> Vec<Value> {
    live.rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .map(|(_, v)| v)
        .filter(|v| v.get("method").is_some() && v.get("id").is_some())
        .collect()
}

fn sent_methods(live: &Live, fx: &Rpc) -> Vec<String> {
    live.rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .filter_map(|(_, v)| v["method"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_b_modern_stdio_discovers_and_every_request_carries_meta() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.modern_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Modern);
    fx.engine.mcp_list("t", McpCallKind::Prompt).await.unwrap();
    live.drain(Duration::from_millis(200)).await;

    let requests = sent_requests(&live, &fx);
    assert!(requests.len() >= 2, "{requests:?}");
    let first = &requests[0];
    assert_eq!(first["method"], "server/discover");
    let meta = &first["params"]["_meta"];
    assert_eq!(meta[VERSION_KEY], "2026-07-28");
    assert_eq!(
        meta["io.modelcontextprotocol/clientInfo"]["name"],
        "Sendrook"
    );
    assert!(
        meta.get("io.modelcontextprotocol/clientCapabilities")
            .is_some(),
        "{first}"
    );
    assert!(!sent_methods(&live, &fx).iter().any(|m| m == "initialize"));
    for r in &requests[1..] {
        assert_eq!(r["params"]["_meta"][VERSION_KEY], "2026-07-28", "{r}");
    }
    assert!(requests.iter().any(|r| r["method"] == "prompts/list"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_modern_http_call_headers() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Modern);
    fx.engine
        .mcp_call(
            "t",
            search_call(),
            &SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let call = posts_to(&fx, "/mcp")
        .into_iter()
        .find(|r| body(r)["method"] == "tools/call")
        .expect("a tools/call POST");
    assert_eq!(call.header("MCP-Protocol-Version"), Some("2026-07-28"));
    assert_eq!(call.header("Mcp-Method"), Some("tools/call"));
    assert_eq!(call.header("Mcp-Name"), Some("search_files"));
    assert_eq!(
        call.header("Accept"),
        Some("application/json, text/event-stream")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_legacy_stdio_discover_error_then_initialize_then_initialized() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    live.drain(Duration::from_millis(200)).await;
    let methods = sent_methods(&live, &fx);
    let at = |m: &str| {
        methods
            .iter()
            .position(|x| x == m)
            .unwrap_or_else(|| panic!("no {m} in {methods:?}"))
    };
    assert!(
        at("server/discover") < at("initialize")
            && at("initialize") < at("notifications/initialized"),
        "{methods:?}"
    );
    let received = live.rpc_lines(&fx.engine, MessageDir::Received);
    assert!(
        received.iter().any(|(_, v)| v["error"]["code"] == -32601),
        "{received:?}"
    );
    let init = sent_requests(&live, &fx)
        .into_iter()
        .find(|v| v["method"] == "initialize")
        .unwrap();
    let params = &init["params"];
    assert_eq!(params["protocolVersion"], "2025-11-25");
    assert_eq!(params["capabilities"], json!({}));
    assert_eq!(params["clientInfo"]["name"], "Sendrook", "{params}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_g_legacy_http_session_headers_then_delete_on_close() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.legacy_remote).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    let posts = posts_to(&fx, "/legacy");
    assert_eq!(body(&posts[0])["method"], "server/discover");
    let init = posts
        .iter()
        .position(|r| body(r)["method"] == "initialize")
        .expect("initialize after the probe");
    assert!(init >= 1);
    let after = &posts[init + 1..];
    assert!(after.iter().any(|r| body(r)["method"] == "tools/list"));
    for r in after {
        assert_eq!(r.header("Mcp-Session-Id"), Some("s-1"), "{r:?}");
        assert_eq!(
            r.header("MCP-Protocol-Version"),
            Some("2025-11-25"),
            "{r:?}"
        );
    }

    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let mcp = &fx.mcp;
    eventually(
        || {
            mcp.requests().iter().any(|r| {
                r.method == "DELETE"
                    && r.path == "/legacy"
                    && r.header("Mcp-Session-Id") == Some("s-1")
            })
        },
        "DELETE /legacy with s-1",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_expired_http_session_initializes_exactly_once_more() {
    let mut expire = None;
    let fx = rpc_with(|ws, _| expire = Some(add(ws, http_mcp_request("Expire", "/legacy-expire"))))
        .await;
    let mut live = fx.live("t", expire.unwrap()).await;
    live.ready().await;
    let tools = fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    assert_eq!(tools.len(), 6);
    let posts = posts_to(&fx, "/legacy-expire");
    let inits = posts
        .iter()
        .filter(|r| body(r)["method"] == "initialize")
        .count();
    assert_eq!(inits, 2);
    let last_list = posts
        .iter()
        .rev()
        .find(|r| body(r)["method"] == "tools/list")
        .unwrap();
    assert_eq!(last_list.header("Mcp-Session-Id"), Some("s-2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_h_ready_carries_the_server_and_no_open_event() {
    let fx = rpc().await;
    for (tab, id, era, version) in [
        ("m", fx.ids.modern_tools, McpEra::Modern, "2026-07-28"),
        ("l", fx.ids.local_tools, McpEra::Legacy, "2025-11-25"),
        ("r", fx.ids.remote_tools, McpEra::Modern, "2026-07-28"),
        ("h", fx.ids.legacy_remote, McpEra::Legacy, "2025-11-25"),
    ] {
        let mut live = fx.live(tab, id).await;
        let events = live
            .until(|e| matches!(e, SessionEvent::Ready { .. }))
            .await;
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, SessionEvent::Open { .. })),
            "{tab}: {events:?}"
        );
        let Some(SessionEvent::Ready { server }) = events.last() else {
            unreachable!()
        };
        assert_eq!(server.era, era, "{tab}");
        assert_eq!(server.protocol_version, version, "{tab}");
        assert_eq!(server.name, "files-mcp");
        assert_eq!(server.version, "1.0.0");
        assert!(server.tools && server.resources && server.prompts, "{tab}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_i_http_401_closes_by_error_with_the_status() {
    let mut denied = None;
    let fx = rpc_with(|ws, _| denied = Some(add(ws, http_mcp_request("Denied", "/mcp-401")))).await;
    let mut live = fx.live("t", denied.unwrap()).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "mcp.http_status");
    assert_eq!(detail.get("status").map(String::as_str), Some("401"));
}

/// `at_unix_us` of the sent `server/discover` and `initialize` lines.
fn probe_and_init(live: &Live, fx: &Rpc) -> (u64, u64) {
    let sent = live.rpc_lines(&fx.engine, MessageDir::Sent);
    let at = |method: &str| {
        sent.iter()
            .find(|(_, v)| v["method"] == method)
            .unwrap_or_else(|| panic!("no {method}"))
            .0
            .at_unix_us
    };
    (at("server/discover"), at("initialize"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_j_invalid_params_or_silence_fall_back_to_legacy() {
    let fx = rpc().await;
    fx.set_command(fx.ids.local_tools, &stdio_command("--era legacy-32602"))
        .await;
    let mut live = fx.live("a", fx.ids.local_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    let (probe, init) = probe_and_init(&live, &fx);
    assert!(init > probe);

    fx.set_command(fx.ids.local_tools, &stdio_command("--era legacy-silent"))
        .await;
    let started = Instant::now();
    let mut live = fx.live("b", fx.ids.local_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    assert!(started.elapsed() < WAIT, "{:?}", started.elapsed());
    let (probe, init) = probe_and_init(&live, &fx);
    let waited = init - probe;
    // Stamps are taken when the engine reads each log line off its channel, not when
    // the 3 s probe timer starts, so the probe's stamp may lag the timer by a few ms.
    assert!((2_990_000..4_000_000).contains(&waited), "{waited} µs");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_k_unknown_legacy_version_refused_older_one_accepted() {
    let fx = rpc().await;
    fx.set_command(
        fx.ids.local_tools,
        &stdio_command("--era legacy --version 1999-01-01"),
    )
    .await;
    let mut live = fx.live("a", fx.ids.local_tools).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "mcp.version_unsupported");
    assert_eq!(
        detail.get("version").map(String::as_str),
        Some("1999-01-01")
    );

    fx.set_command(
        fx.ids.local_tools,
        &stdio_command("--era legacy --version 2024-11-05"),
    )
    .await;
    let mut live = fx.live("b", fx.ids.local_tools).await;
    let server = live.ready().await;
    assert_eq!(server.era, McpEra::Legacy);
    assert_eq!(server.protocol_version, "2024-11-05");
}
