//! The MCP protocol of server A over HTTP (both eras), of `Dispatcher` instances, and of
//! `serve_lines` on in-memory streams; client C against server A.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-03.a | `ac03_a_discover_lists_versions_capabilities_and_server` |
//! | AC-03.b | `ac03_b_tools_list_has_ttl_and_private_cache_scope` |
//! | AC-03.c | `ac03_c_name_or_method_header_unlike_body_is_refused` |
//! | AC-03.d | `ac03_d_unsupported_version_header_lists_supported` |
//! | AC-03.e | `ac03_e_unknown_method_is_not_found` |
//! | AC-03.f | `ac03_f_modern_meta_without_version_header_is_refused` |
//! | AC-03.g | `ac03_g_get_options_delete_are_405_other_paths_404` |
//! | AC-03.h | `ac03_h_modern_answers_carry_no_session_and_ignore_one` |
//! | AC-03.i | `ac03_i_answers_are_json_and_modern_calls_complete` |
//! | AC-04.a | `ac04_a_initialize_echoes_known_versions_else_latest_legacy` |
//! | AC-04.b | `ac04_b_session_ids_come_from_the_given_generator` |
//! | AC-04.c | `ac04_c_legacy_without_session_is_400_unknown_session_404` |
//! | AC-04.d | `ac04_d_delete_ends_the_session` |
//! | AC-04.e | `ac04_e_notification_and_response_are_accepted_without_body` |
//! | AC-04.f | `ac04_f_ping_answers_empty_object` |
//! | AC-04.g | `ac04_g_batch_only_in_a_2025_03_26_session` |
//! | AC-04.h | `ac04_h_at_most_32_sessions_oldest_dropped` |
//! | AC-04.i | `ac04_i_sessions_belong_to_one_dispatcher` |
//! | AC-04.j | `ac04_j_session_version_header_checked_missing_means_oldest` |
//! | AC-05.a | `ac05_a_unparsable_body_is_parse_error_with_null_id` |
//! | AC-05.b | `ac05_b_missing_method_is_invalid_request` |
//! | AC-05.c | `ac05_c_unknown_tool_is_invalid_params_not_is_error` |
//! | AC-05.d | `ac05_d_text_block_parses_to_structured_content` |
//! | AC-05.e | `ac05_e_structured_content_only_from_2025_06_18` |
//! | AC-06.a | `ac06_a_serve_lines_writes_one_object_per_line` |
//! | AC-06.b | `ac06_b_client_connects_modern_and_lists_four_tools` |
//! | AC-06.c | `ac06_c_serve_lines_legacy_is_one_implicit_session` |

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_mcp::client::{Client, ClientInfo};
use sendrook_mcp::http::HttpTransport;
use sendrook_mcp::server::{Dispatcher, HttpIn, ServerInfo};
use sendrook_mcp_server::session_id;
use sendrook_model::{
    HeaderOrigin, McpCallKind, McpEra, RequestSettings, ResolvedBody, ResolvedHeader,
    ResolvedRequest,
};
use serde_json::{Value, json};

use super::support::{CLIENT, Fx, MODERN, SUPPORTED, legacy_call, modern_body};

const TOOLS: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn assert_rpc_error(r: &super::support::Resp, status: u16, code: i64) -> Value {
    assert_eq!(r.status, status, "{}", r.text());
    let v = r.json();
    assert_eq!(v["error"]["code"], json!(code), "{v}");
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_discover_lists_versions_capabilities_and_server() {
    let fx = Fx::start(vec![]).await;
    let r = fx.send(fx.modern("server/discover", json!({}))).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let res = &r.json()["result"];
    assert_eq!(res["supportedVersions"], json!(SUPPORTED));
    assert!(res["capabilities"]["tools"].is_object(), "{res}");
    assert_eq!(res["serverInfo"]["name"], "sendrook");
    assert_eq!(res["resultType"], "complete");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_tools_list_has_ttl_and_private_cache_scope() {
    let fx = Fx::start(vec![]).await;
    let r = fx.send(fx.modern("tools/list", json!({}))).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let res = &r.json()["result"];
    assert!(res["ttlMs"].as_f64().is_some_and(|t| t > 0.0), "{res}");
    assert_eq!(res["cacheScope"], "private");
    assert_eq!(res["resultType"], "complete");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_name_or_method_header_unlike_body_is_refused() {
    let fx = Fx::start(vec![]).await;
    let call = json!({"name": "list_workspaces", "arguments": {}});
    let wrong_name = fx
        .modern("tools/call", call.clone())
        .set("Mcp-Name", "get_request");
    assert_rpc_error(&fx.send(wrong_name).await, 400, -32020);
    let wrong_method = fx
        .modern("tools/call", call)
        .set("Mcp-Method", "tools/list");
    assert_rpc_error(&fx.send(wrong_method).await, 400, -32020);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_unsupported_version_header_lists_supported() {
    let fx = Fx::start(vec![]).await;
    let req = fx
        .modern("tools/list", json!({}))
        .set("MCP-Protocol-Version", "2099-01-01");
    let v = assert_rpc_error(&fx.send(req).await, 400, -32022);
    assert_eq!(v["error"]["data"]["supported"], json!(SUPPORTED));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_unknown_method_is_not_found() {
    let fx = Fx::start(vec![]).await;
    let r = fx.send(fx.modern("resources/list", json!({}))).await;
    assert_rpc_error(&r, 404, -32601);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_modern_meta_without_version_header_is_refused() {
    let fx = Fx::start(vec![]).await;
    let req = fx
        .modern("tools/list", json!({}))
        .without("MCP-Protocol-Version");
    assert_rpc_error(&fx.send(req).await, 400, -32020);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_g_get_options_delete_are_405_other_paths_404() {
    let fx = Fx::start(vec![]).await;
    for method in ["GET", "OPTIONS", "DELETE"] {
        let r = fx.send(fx.req(method, "/mcp")).await;
        assert_eq!(r.status, 405, "{method} /mcp: {}", r.text());
    }
    let mut other = fx.post(&modern_body(1, "tools/list", json!({})));
    other.path = "/".into();
    let r = fx.send(other).await;
    assert_eq!(r.status, 404, "POST /: {}", r.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_h_modern_answers_carry_no_session_and_ignore_one() {
    let fx = Fx::start(vec![]).await;
    for (m, p) in [
        ("server/discover", json!({})),
        ("tools/list", json!({})),
        (
            "tools/call",
            json!({"name": "list_workspaces", "arguments": {}}),
        ),
        ("resources/list", json!({})),
    ] {
        let r = fx.send(fx.modern(m, p)).await;
        assert!(r.header("mcp-session-id").is_none(), "{m}: {:?}", r.headers);
    }
    let req = fx
        .modern("tools/list", json!({}))
        .set("Mcp-Session-Id", "0123456789abcdef0123456789abcdef");
    let r = fx.send(req).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.header("mcp-session-id").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_i_answers_are_json_and_modern_calls_complete() {
    let fx = Fx::start(vec![]).await;
    let reqs = [
        fx.modern("server/discover", json!({})),
        fx.modern("tools/list", json!({})),
        fx.modern("resources/list", json!({})),
        fx.modern("tools/list", json!({}))
            .set("MCP-Protocol-Version", "2099-01-01"),
        fx.post(&json!({"jsonrpc": "2.0", "id": 1})),
        fx.req("POST", "/mcp").body("{"),
    ];
    for req in reqs {
        let r = fx.send(req).await;
        if r.body.is_empty() {
            continue;
        }
        let ct = r.header("content-type").unwrap_or_default();
        assert!(ct.starts_with("application/json"), "{ct}: {}", r.text());
    }
    let result = fx.call("list_workspaces", json!({})).await;
    assert_eq!(result["resultType"], "complete", "{result}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_initialize_echoes_known_versions_else_latest_legacy() {
    let fx = Fx::start(vec![]).await;
    for (asked, got) in [
        ("2025-11-25", "2025-11-25"),
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2025-11-25"),
        ("1999-01-01", "2025-11-25"),
    ] {
        let (r, _) = fx.initialize(asked, CLIENT).await;
        assert_eq!(r.status, 200, "{asked}: {}", r.text());
        let res = &r.json()["result"];
        assert_eq!(res["protocolVersion"], got, "{asked}");
        assert!(!res["capabilities"]["tools"].is_null(), "{res}");
        assert_eq!(res["serverInfo"]["name"], "sendrook");
    }
}

fn info() -> ServerInfo {
    ServerInfo {
        name: "sendrook".into(),
        version: "1".into(),
        instructions: None,
    }
}

/// A `Dispatcher` over X with session ids `s1`, `s2`, ….
fn counting(fx: &Fx) -> Dispatcher {
    let n = AtomicUsize::new(0);
    Dispatcher::new(
        Arc::clone(&fx.tools),
        info(),
        Box::new(move || format!("s{}", n.fetch_add(1, Ordering::SeqCst) + 1)),
    )
}

fn http_in(body: &Value, extra: &[(&str, &str)]) -> HttpIn {
    let mut headers = vec![
        ("Content-Type".to_owned(), "application/json".to_owned()),
        (
            "Accept".to_owned(),
            "application/json, text/event-stream".to_owned(),
        ),
    ];
    headers.extend(
        extra
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned())),
    );
    HttpIn {
        method: "POST".into(),
        path: "/mcp".into(),
        headers,
        body: body.to_string().into_bytes().into(),
    }
}

fn init_body(v: &str) -> Value {
    rpc(
        1,
        "initialize",
        json!({"protocolVersion": v, "capabilities": {},
            "clientInfo": {"name": CLIENT, "version": "1"}}),
    )
}

fn session_of(out: &sendrook_mcp::server::HttpOut) -> Option<String> {
    (out.headers.iter())
        .find(|(n, _)| n.eq_ignore_ascii_case("mcp-session-id"))
        .map(|(_, v)| v.clone())
}

fn is_hex32(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_session_ids_come_from_the_given_generator() {
    let fx = Fx::start(vec![]).await;
    let d = counting(&fx);
    for want in ["s1", "s2"] {
        let out = d
            .answer_http(
                http_in(&init_body("2025-06-18"), &[]),
                CancellationToken::new(),
            )
            .await;
        assert_eq!(out.status, 200);
        assert_eq!(session_of(&out).as_deref(), Some(want));
    }
    let (a, b) = (session_id(), session_id());
    assert!(is_hex32(&a) && is_hex32(&b), "{a} {b}");
    assert_ne!(a, b);
    let (_, s1) = fx.initialize("2025-06-18", CLIENT).await;
    let (_, s2) = fx.initialize("2025-06-18", CLIENT).await;
    let (s1, s2) = (s1.unwrap(), s2.unwrap());
    assert!(is_hex32(&s1) && is_hex32(&s2), "{s1} {s2}");
    assert_ne!(s1, s2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_legacy_without_session_is_400_unknown_session_404() {
    let fx = Fx::start(vec![]).await;
    let list = rpc(2, "tools/list", json!({}));
    let r = fx
        .send(fx.post(&list).set("MCP-Protocol-Version", "2025-06-18"))
        .await;
    assert_eq!(r.status, 400, "{}", r.text());
    let r = fx
        .send(fx.in_session("ffffffffffffffffffffffffffffffff", "2025-06-18", &list))
        .await;
    assert_eq!(r.status, 404, "{}", r.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_delete_ends_the_session() {
    let fx = Fx::start(vec![]).await;
    let s1 = fx.legacy("2025-06-18").await;
    let del = fx
        .req("DELETE", "/mcp")
        .set("Mcp-Session-Id", &s1)
        .set("MCP-Protocol-Version", "2025-06-18");
    assert_eq!(fx.send(del).await.status, 204);
    let r = fx
        .send(fx.in_session(&s1, "2025-06-18", &rpc(2, "tools/list", json!({}))))
        .await;
    assert_eq!(r.status, 404, "{}", r.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_notification_and_response_are_accepted_without_body() {
    let fx = Fx::start(vec![]).await;
    let (_, s1) = fx.initialize("2025-06-18", CLIENT).await;
    let s1 = s1.unwrap();
    for body in [
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 5, "result": {}}),
    ] {
        let r = fx.send(fx.in_session(&s1, "2025-06-18", &body)).await;
        assert_eq!(r.status, 202, "{body}: {}", r.text());
        assert!(r.body.is_empty(), "{}", r.text());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_ping_answers_empty_object() {
    let fx = Fx::start(vec![]).await;
    let s1 = fx.legacy("2025-06-18").await;
    let r = fx
        .send(fx.in_session(&s1, "2025-06-18", &rpc(3, "ping", json!({}))))
        .await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["result"], json!({}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_batch_only_in_a_2025_03_26_session() {
    let fx = Fx::start(vec![]).await;
    let batch = json!([
        rpc(1, "tools/list", json!({})),
        rpc(2, "tools/list", json!({}))
    ]);
    let old = fx.legacy("2025-03-26").await;
    let r = fx.send(fx.in_session(&old, "2025-03-26", &batch)).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    let ids: Vec<&Value> = (v.as_array().expect("an array").iter())
        .map(|x| &x["id"])
        .collect();
    assert_eq!(ids, [&json!(1), &json!(2)], "{v}");
    let new = fx.legacy("2025-11-25").await;
    let v = fx
        .send(fx.in_session(&new, "2025-11-25", &batch))
        .await
        .json();
    assert!(v.is_object(), "one response: {v}");
    assert_eq!(v["error"]["code"], json!(-32600), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_at_most_32_sessions_oldest_dropped() {
    let fx = Fx::start(vec![]).await;
    let mut ids = Vec::new();
    for _ in 0..33 {
        ids.push(fx.legacy("2025-06-18").await);
    }
    let list = rpc(2, "tools/list", json!({}));
    let first = fx.send(fx.in_session(&ids[0], "2025-06-18", &list)).await;
    assert_eq!(first.status, 404, "{}", first.text());
    let last = fx.send(fx.in_session(&ids[32], "2025-06-18", &list)).await;
    assert_eq!(last.status, 200, "{}", last.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_i_sessions_belong_to_one_dispatcher() {
    let fx = Fx::start(vec![]).await;
    let (d1, d2) = (counting(&fx), counting(&fx));
    let out = d1
        .answer_http(
            http_in(&init_body("2025-06-18"), &[]),
            CancellationToken::new(),
        )
        .await;
    let s1 = session_of(&out).expect("session");
    let list = rpc(2, "tools/list", json!({}));
    let hdr = [
        ("Mcp-Session-Id", s1.as_str()),
        ("MCP-Protocol-Version", "2025-06-18"),
    ];
    let own = d1
        .answer_http(http_in(&list, &hdr), CancellationToken::new())
        .await;
    assert_eq!(own.status, 200, "{}", String::from_utf8_lossy(&own.body));
    let other = d2
        .answer_http(http_in(&list, &hdr), CancellationToken::new())
        .await;
    assert_eq!(other.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_j_session_version_header_checked_missing_means_oldest() {
    let fx = Fx::start(vec![]).await;
    let s = fx.legacy("2025-11-25").await;
    let call = legacy_call(4, "list_workspaces", json!({}));
    let r = fx.send(fx.in_session(&s, "2099-01-01", &call)).await;
    assert_eq!(r.status, 400, "{}", r.text());
    let bare = fx.post(&call).set("Mcp-Session-Id", &s);
    let r = fx.send(bare).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let res = &r.json()["result"];
    assert!(res.get("structuredContent").is_none(), "{res}");
    assert!(res["content"][0]["text"].is_string(), "{res}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_unparsable_body_is_parse_error_with_null_id() {
    let fx = Fx::start(vec![]).await;
    let r = fx.send(fx.req("POST", "/mcp").body("{")).await;
    let v = assert_rpc_error(&r, 200, -32700);
    assert_eq!(v["id"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_missing_method_is_invalid_request() {
    let fx = Fx::start(vec![]).await;
    let r = fx.send(fx.post(&json!({"jsonrpc": "2.0", "id": 1}))).await;
    assert_eq!(r.json()["error"]["code"], json!(-32600), "{}", r.text());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_unknown_tool_is_invalid_params_not_is_error() {
    let fx = Fx::start(vec![]).await;
    let r = fx
        .send(fx.modern("tools/call", json!({"name": "drop_db", "arguments": {}})))
        .await;
    let v = r.json();
    assert_eq!(v["error"]["code"], json!(-32602), "{v}");
    assert!(v.get("result").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_text_block_parses_to_structured_content() {
    let fx = Fx::start(vec![]).await;
    let result = fx.call("list_workspaces", json!({})).await;
    let content = result["content"].as_array().unwrap();
    assert_eq!(content.len(), 1, "{result}");
    assert_eq!(content[0]["type"], "text");
    let parsed: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(parsed, result["structuredContent"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_structured_content_only_from_2025_06_18() {
    let fx = Fx::start(vec![]).await;
    let call = legacy_call(4, "list_workspaces", json!({}));
    let old = fx.legacy("2025-03-26").await;
    let res = fx
        .send(fx.in_session(&old, "2025-03-26", &call))
        .await
        .json()["result"]
        .clone();
    assert!(res.get("structuredContent").is_none(), "{res}");
    assert!(res["content"][0]["text"].is_string(), "{res}");
    let new = fx.legacy("2025-06-18").await;
    let res = fx
        .send(fx.in_session(&new, "2025-06-18", &call))
        .await
        .json()["result"]
        .clone();
    assert!(res["structuredContent"].is_object(), "{res}");
}

/// Runs `serve_lines` over `lines` (one per input line) and returns the output lines.
async fn serve(fx: &Fx, lines: &[Value]) -> Vec<String> {
    let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let mut out: Vec<u8> = Vec::new();
    let d = counting(fx);
    tokio::time::timeout(
        Duration::from_secs(10),
        d.serve_lines(input.as_bytes(), &mut out, CancellationToken::new()),
    )
    .await
    .expect("serve_lines ends at EOF")
    .expect("serve_lines is Ok");
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_serve_lines_writes_one_object_per_line() {
    let fx = Fx::start(vec![]).await;
    let lines = serve(
        &fx,
        &[
            modern_body(1, "server/discover", json!({})),
            modern_body(2, "tools/list", json!({})),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ],
    )
    .await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (line, id) in lines.iter().zip([1, 2]) {
        let v: Value = serde_json::from_str(line).unwrap();
        assert!(v.is_object(), "{line}");
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], json!(id), "{line}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_client_connects_modern_and_lists_four_tools() {
    let fx = Fx::start(vec![]).await;
    let base = ResolvedRequest {
        method: "POST".into(),
        url: format!("http://127.0.0.1:{}/mcp", fx.port),
        params: Vec::new(),
        headers: vec![ResolvedHeader {
            name: "Authorization".into(),
            value: format!("Bearer {}", fx.token),
            origin: HeaderOrigin::auto(),
        }],
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    };
    let (transport, incoming) = HttpTransport::new(base, Default::default());
    let (log, _log_rx) = tokio::sync::mpsc::channel(4096);
    let client = ClientInfo {
        name: CLIENT.into(),
        version: "1".into(),
    };
    let (c, server) = Client::connect(transport, incoming, client, log, Duration::from_secs(5))
        .await
        .expect("connect");
    assert_eq!(server.era, McpEra::Modern);
    assert_eq!(server.protocol_version, MODERN);
    let names: Vec<String> = (c.list(McpCallKind::Tool).await.expect("list").into_iter())
        .map(|t| t.name)
        .collect();
    assert_eq!(names, TOOLS);
    c.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_serve_lines_legacy_is_one_implicit_session() {
    let fx = Fx::start(vec![]).await;
    let script = |v: &str| {
        vec![
            init_body(v),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            rpc(2, "tools/list", json!({})),
            legacy_call(3, "list_workspaces", json!({})),
        ]
    };
    let lines = serve(&fx, &script("2025-06-18")).await;
    assert_eq!(lines.len(), 3, "{lines:?}");
    let v: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(v[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(v[1]["result"]["tools"].is_array(), "{}", v[1]);
    assert!(v[2]["result"]["structuredContent"].is_object(), "{}", v[2]);
    let mut old = script("2025-03-26");
    old.push(json!([
        rpc(5, "tools/list", json!({})),
        rpc(6, "tools/list", json!({}))
    ]));
    let lines = serve(&fx, &old).await;
    let v: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        v[2]["result"].get("structuredContent").is_none(),
        "{}",
        v[2]
    );
    let batch = v.last().unwrap();
    let ids: Vec<&Value> = (batch.as_array().expect("batch answer").iter())
        .map(|x| &x["id"])
        .collect();
    assert_eq!(ids, [&json!(5), &json!(6)], "{batch}");
}
