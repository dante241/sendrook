//! AC-13: MCP spec eras: modern `server/discover`, legacy `initialize`, HTTP sessions.

use std::time::Instant;

use sendrook_mcp::fixture::RecordedHttp;
use sendrook_model::{McpCallKind, McpEra, MessageDir, SessionEvent};
use serde_json::{Value, json};

use super::support::*;

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

fn body(r: &RecordedHttp) -> Value {
    serde_json::from_str(&r.body).unwrap_or(Value::Null)
}

fn posts_of(fx: &Rpc, path: &str) -> Vec<RecordedHttp> {
    fx.mcp
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST" && r.path == path)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_modern_first_request_is_discover_with_meta() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.modern_tools).await;
    live.ready().await;
    let sent = live.rpc_lines(&fx.engine, MessageDir::Sent);
    let (_, first) = sent.first().expect("a sent line");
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
    assert!(!sent.iter().any(|(_, v)| v["method"] == "initialize"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_modern_every_request_carries_the_version() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.modern_tools).await;
    live.ready().await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    live.drain(std::time::Duration::from_millis(200)).await;
    let requests: Vec<Value> = live
        .rpc_lines(&fx.engine, MessageDir::Sent)
        .into_iter()
        .map(|(_, v)| v)
        .filter(|v| v.get("method").is_some() && v.get("id").is_some())
        .collect();
    assert!(requests.len() >= 2, "{requests:?}");
    for r in &requests {
        assert_eq!(r["params"]["_meta"][VERSION_KEY], "2026-07-28", "{r}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_modern_http_headers() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.remote_tools).await;
    live.ready().await;
    fx.engine
        .mcp_call(
            "t",
            search_call(),
            &Default::default(),
            sendrook_engine::CancellationToken::new(),
        )
        .await
        .unwrap();
    let call = posts_of(&fx, "/mcp")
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
async fn ac13_d_legacy_stdio_falls_back_to_initialize() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.local_tools).await;
    live.ready().await;
    live.drain(std::time::Duration::from_millis(200)).await;
    let sent = live.rpc_lines(&fx.engine, MessageDir::Sent);
    let methods: Vec<&str> = sent
        .iter()
        .filter_map(|(_, v)| v["method"].as_str())
        .collect();
    let discover = methods
        .iter()
        .position(|m| *m == "server/discover")
        .unwrap();
    let init = methods.iter().position(|m| *m == "initialize").unwrap();
    let initialized = methods
        .iter()
        .position(|m| *m == "notifications/initialized")
        .unwrap();
    assert!(discover < init && init < initialized, "{methods:?}");
    let received = live.rpc_lines(&fx.engine, MessageDir::Received);
    assert!(
        received.iter().any(|(_, v)| v["error"]["code"] == -32601),
        "{received:?}"
    );
    let params = &sent
        .iter()
        .find(|(_, v)| v["method"] == "initialize")
        .unwrap()
        .1["params"];
    assert_eq!(params["protocolVersion"], "2025-11-25");
    assert_eq!(params["capabilities"], json!({}));
    assert!(params.get("clientInfo").is_some(), "{params}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_legacy_http_probe_400_then_session_headers() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.legacy_remote).await;
    live.ready().await;
    fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    let posts = posts_of(&fx, "/legacy");
    let init = posts
        .iter()
        .position(|r| body(r)["method"] == "initialize")
        .expect("initialize");
    assert!(init >= 1, "no probe before initialize");
    assert_eq!(body(&posts[0])["method"], "server/discover");
    for r in &posts[init + 1..] {
        assert_eq!(r.header("Mcp-Session-Id"), Some("s-1"), "{r:?}");
        assert_eq!(
            r.header("MCP-Protocol-Version"),
            Some("2025-11-25"),
            "{r:?}"
        );
    }
    assert!(
        posts[init + 1..]
            .iter()
            .any(|r| body(r)["method"] == "tools/list")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_expired_session_initializes_once_more() {
    let mut expire = None;
    let fx = rpc_with(|ws, _| {
        expire = Some(add(ws, http_mcp_request("Expire", "/legacy-expire")));
    })
    .await;
    let mut live = fx.live("t", expire.unwrap()).await;
    live.ready().await;
    let tools = fx.engine.mcp_list("t", McpCallKind::Tool).await.unwrap();
    assert_eq!(tools.len(), 6);
    let posts = posts_of(&fx, "/legacy-expire");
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
async fn ac13_g_closing_legacy_http_deletes_the_session() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.legacy_remote).await;
    live.ready().await;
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
        "DELETE /legacy",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_h_ready_server_info_and_no_open() {
    let fx = rpc().await;
    for (tab, id, era, version) in [
        ("m", fx.ids.modern_tools, McpEra::Modern, "2026-07-28"),
        ("l", fx.ids.local_tools, McpEra::Legacy, "2025-11-25"),
    ] {
        let mut live = fx.live(tab, id).await;
        let events = live
            .until(|e| matches!(e, SessionEvent::Ready { .. }))
            .await;
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, SessionEvent::Open { .. })),
            "{events:?}"
        );
        let Some(SessionEvent::Ready { server }) = events.last() else {
            unreachable!()
        };
        assert_eq!(server.era, era);
        assert_eq!(server.protocol_version, version);
        assert_eq!(server.name, "files-mcp");
        assert_eq!(server.version, "1.0.0");
        assert!(server.tools && server.resources && server.prompts);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_i_http_401_closes_with_http_status() {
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
async fn ac13_j_any_probe_error_or_silence_means_legacy() {
    let fx = rpc().await;
    fx.set_command(fx.ids.local_tools, &stdio_command("--era legacy-32602"))
        .await;
    let mut live = fx.live("a", fx.ids.local_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    let (probe, init) = probe_and_init(&live, &fx);
    assert!(init > probe);

    fx.set_command(fx.ids.modern_tools, &stdio_command("--era legacy-silent"))
        .await;
    let started = Instant::now();
    let mut live = fx.live("b", fx.ids.modern_tools).await;
    assert_eq!(live.ready().await.era, McpEra::Legacy);
    assert!(started.elapsed().as_secs() < 5);
    let (probe, init) = probe_and_init(&live, &fx);
    let waited = init - probe;
    assert!((3_000_000..4_000_000).contains(&waited), "{waited} µs");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_k_legacy_version_accepted_or_refused() {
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
