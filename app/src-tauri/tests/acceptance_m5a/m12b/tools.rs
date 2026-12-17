//! The four tools of Toolbox X behind server A: their definitions and output schemas,
//! the trusted-only reads, the masked request, the permission asked before every send,
//! the masked answer, and cancellation.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-11.a–e | `ac11_*` |
//! | AC-12.a–c | `ac12_*` |
//! | AC-13.a–e | `ac13_*` |
//! | AC-14.b–d | `ac14_*` |
//! | AC-15.b–c | `ac15_*` |
//! | AC-16.a–i | `ac16_*` |
//! | AC-17.b–e | `ac17_*` |
//! | AC-18.a–d | `ac18_*` |
//!
//! Elsewhere: AC-14.a, AC-15.a, AC-17.a and the engine half of AC-17.e (engine suite).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use boon::{Compiler, Draft, Schemas};
use sendrook_engine::CancellationToken;
use sendrook_mcp::server::{Dispatcher, ServerInfo, ToolResult};
use sendrook_mcp_server::{CallCx, Decision, PAGE_SIZE};
use sendrook_model::{EnvironmentSelection, McpOutcome, RequestEdit, RequestKind, SendContext};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::support::{
    CLIENT, Fx, JWT, PEM_BODY, SECRET, WAIT, assert_no_secret, error_code, modern_body, must,
};

const TOOLS: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

async fn tool_defs(fx: &Fx) -> Vec<Value> {
    let r = fx.send(fx.modern("tools/list", json!({}))).await;
    assert_eq!(r.status, 200, "{}", r.text());
    r.json()["result"]["tools"].as_array().unwrap().clone()
}

/// Asserts an `isError` result of `code` with `args` (when given).
fn assert_error(result: &Value, code: &str, args: Option<Value>) {
    assert_eq!(error_code(result), code, "{result}");
    if let Some(a) = args {
        assert_eq!(result["structuredContent"]["args"], a, "{result}");
    }
}

/// Every request node of `nodes` in tree order.
fn requests(nodes: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for n in nodes.as_array().into_iter().flatten() {
        if n["kind"] == "request" {
            out.push(n.clone());
        }
        out.extend(requests(&n["children"]));
    }
    out
}

/// The node named `name` anywhere in `nodes`.
fn node(nodes: &Value, name: &str) -> Option<Value> {
    for n in nodes.as_array().into_iter().flatten() {
        if n["name"] == name {
            return Some(n.clone());
        }
        if let Some(found) = node(&n["children"], name) {
            return Some(found);
        }
    }
    None
}

fn names(nodes: &[Value]) -> Vec<String> {
    nodes
        .iter()
        .map(|n| n["name"].as_str().unwrap().to_owned())
        .collect()
}

fn root(p: &Path) -> Value {
    json!(p.display().to_string())
}

/// All pages of `list_collections {workspace}`.
async fn pages(fx: &Fx, workspace: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let mut args = json!({"workspace": workspace});
    loop {
        let page = fx.call_ok("list_collections", args.clone()).await;
        let next = page.get("nextCursor").cloned();
        out.push(page);
        match next {
            Some(c) => args["cursor"] = c,
            None => return out,
        }
        assert!(out.len() < 10, "endless pages");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_four_tools_in_order() {
    let fx = Fx::start(vec![]).await;
    let got: Vec<Value> = tool_defs(&fx)
        .await
        .iter()
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(got, TOOLS.map(|t| json!(t)));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_every_tool_is_described_with_closed_schemas() {
    let fx = Fx::start(vec![]).await;
    for t in tool_defs(&fx).await {
        for field in ["title", "description"] {
            assert!(
                t[field].as_str().is_some_and(|s| !s.is_empty()),
                "{field}: {t}"
            );
        }
        assert_eq!(t["inputSchema"]["type"], "object", "{t}");
        assert_eq!(
            t["inputSchema"]["additionalProperties"],
            json!(false),
            "{t}"
        );
        assert_eq!(t["outputSchema"]["type"], "object", "{t}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_annotations_mark_reads_and_the_send() {
    let fx = Fx::start(vec![]).await;
    for t in tool_defs(&fx).await {
        let want = match t["name"].as_str().unwrap() {
            "send_request" => json!({"readOnlyHint": false, "destructiveHint": true,
                "idempotentHint": false, "openWorldHint": true}),
            _ => json!({"readOnlyHint": true, "openWorldHint": false}),
        };
        assert_eq!(t["annotations"], want, "{}", t["name"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_required_arguments() {
    let fx = Fx::start(vec![]).await;
    for t in tool_defs(&fx).await {
        let required = &t["inputSchema"]["required"];
        match t["name"].as_str().unwrap() {
            "list_workspaces" => assert!(required.is_null() || *required == json!([])),
            "list_collections" => assert_eq!(*required, json!(["workspace"])),
            _ => assert_eq!(*required, json!(["workspace", "request_id"]), "{t}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_structured_content_matches_the_output_schemas() {
    let fx = Fx::with_n(vec![Decision::Allow; 3]).await;
    let mut compiler = Compiler::new();
    compiler.set_default_draft(Draft::V2020_12);
    let mut schemas = Schemas::new();
    let mut index = std::collections::BTreeMap::new();
    for t in tool_defs(&fx).await {
        let name = t["name"].as_str().unwrap().to_owned();
        for (field, kind) in [("inputSchema", "in"), ("outputSchema", "out")] {
            let url = format!("http://tools.test/{name}/{kind}.json");
            compiler.add_resource(&url, t[field].clone()).unwrap();
            let i = (compiler.compile(&url, &mut schemas))
                .unwrap_or_else(|e| panic!("{name} {field}: {e}"));
            if kind == "out" {
                index.insert(name.clone(), i);
            }
        }
    }
    let w = || fx.on_w(fx.w.post_json);
    let mut produced = vec![
        (
            "list_workspaces",
            fx.call_ok("list_workspaces", json!({})).await,
        ),
        (
            "list_collections",
            fx.call_ok("list_collections", json!({"workspace": fx.w.root}))
                .await,
        ),
        ("get_request", fx.call_ok("get_request", w()).await),
    ];
    for page in pages(&fx, &fx.n_root()).await {
        produced.push(("list_collections", page));
    }
    for id in [fx.w.post_json, fx.w.big, fx.w.png] {
        produced.push((
            "send_request",
            fx.call_ok("send_request", fx.on_w(id)).await,
        ));
    }
    for (tool, v) in produced {
        if let Err(e) = schemas.validate(&v, index[tool]) {
            panic!("{tool}: {e}\n{v}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_only_trusted_workspaces_in_order() {
    let fx = Fx::with_n(vec![]).await;
    let v = fx.call_ok("list_workspaces", json!({})).await;
    let got: Vec<Value> = (v["workspaces"].as_array().unwrap().iter())
        .map(|w| w["workspace"].clone())
        .collect();
    assert_eq!(got, [root(&fx.w.root), root(&fx.n_root())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_workspace_entry_with_its_environments() {
    let fx = Fx::start(vec![]).await;
    let v = fx.call_ok("list_workspaces", json!({})).await;
    assert_eq!(
        v["workspaces"][0],
        json!({"workspace": root(&fx.w.root), "name": "Shop", "environments": [
            {"id": fx.w.dev.to_string(), "name": "Dev", "active": true},
            {"id": fx.w.prod.to_string(), "name": "Prod", "active": false}]})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_unknown_argument_is_invalid() {
    let fx = Fx::start(vec![]).await;
    let r = fx.call("list_workspaces", json!({"x": 1})).await;
    assert_error(&r, "mcp_server.invalid_arguments", None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_tree_of_collection_folder_request() {
    let fx = Fx::start(vec![]).await;
    let v = fx
        .call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    let nodes = &v["nodes"];
    let shop = node(nodes, "Shop").expect("Shop");
    assert_eq!(shop["kind"], "collection");
    let auth = node(&shop["children"], "Auth").expect("Auth in Shop");
    assert_eq!(auth["kind"], "folder");
    let post = node(&auth["children"], "Post JSON").expect("Post JSON in Auth");
    assert_eq!(post["kind"], "request");
    assert_eq!(post["id"], json!(fx.w.post_json.to_string()));
    assert_eq!(post["request_kind"], "http");
    assert_eq!(post["method"], "POST");
    for r in requests(nodes) {
        for field in ["id", "request_kind", "method", "url"] {
            assert!(r.get(field).is_some(), "{field}: {r}");
        }
    }
    assert_eq!(node(nodes, "Chat").unwrap()["request_kind"], "websocket");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_urls_are_composed_and_redacted() {
    let fx = Fx::start(vec![]).await;
    let r = fx
        .call("list_collections", json!({"workspace": fx.w.root}))
        .await;
    let post = node(&r["structuredContent"]["nodes"], "Post JSON").unwrap();
    assert_eq!(post["url"], "{{base}}/post?api_key=***");
    assert!(!r.to_string().contains("k-query-1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_query_keeps_matching_requests_and_their_parents() {
    let fx = Fx::start(vec![]).await;
    let v = fx
        .call_ok(
            "list_collections",
            json!({"workspace": fx.w.root, "query": "uuid"}),
        )
        .await;
    assert_eq!(names(&requests(&v["nodes"])), ["Get uuid"]);
    assert!(node(&v["nodes"], "Shop").is_some(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_pages_of_200_requests_until_the_end() {
    let fx = Fx::with_n(vec![]).await;
    let all = pages(&fx, &fx.n_root()).await;
    let counts: Vec<usize> = all.iter().map(|p| requests(&p["nodes"]).len()).collect();
    assert_eq!(counts, [PAGE_SIZE, PAGE_SIZE, 50]);
    assert!(all[0]["nextCursor"].is_string());
    assert!(all[2].get("nextCursor").is_none());
    let got: Vec<String> = all
        .iter()
        .flat_map(|p| names(&requests(&p["nodes"])))
        .collect();
    let want: Vec<String> = (0..450).map(|i| format!("R{i:03}")).collect();
    assert_eq!(got, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_bad_cursor_unknown_workspace_extra_argument() {
    let fx = Fx::start(vec![]).await;
    let w = &fx.w.root;
    for (args, code) in [
        (
            json!({"workspace": w, "cursor": "zzz"}),
            "mcp_server.invalid_arguments",
        ),
        (json!({"workspace": "/nope"}), "mcp_server.not_found"),
        (
            json!({"workspace": w, "extra": 1}),
            "mcp_server.invalid_arguments",
        ),
    ] {
        assert_error(&fx.call("list_collections", args).await, code, None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_get_request_returns_the_masked_request() {
    let fx = Fx::start(vec![]).await;
    let r = fx.call("get_request", fx.on_w(fx.w.post_json)).await;
    let v = &r["structuredContent"];
    assert_eq!(v["method"], "POST");
    assert!(v["url"].as_str().unwrap().contains("/post"), "{v}");
    assert_eq!(v["unsaved"], json!(false));
    let header = (v["headers"].as_array().unwrap().iter())
        .find(|h| h["name"] == "X-Api-Key")
        .expect("X-Api-Key");
    assert_eq!(header["value"], "***");
    assert!(v["auth"].to_string().contains("{{token}}"), "{v}");
    let body = v["body"].to_string();
    assert!(!body.contains(JWT) && body.contains("***"), "{body}");
    let text = r.to_string();
    assert_no_secret(&text);
    assert!(!text.contains(PEM_BODY), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_unsaved_draft_is_read() {
    let fx = Fx::start(vec![]).await;
    let edit = RequestEdit::Url("{{base}}/post2".into());
    must(fx.w.engine.edit_request(fx.w.post_json, edit).await);
    let v = fx.call_ok("get_request", fx.on_w(fx.w.post_json)).await;
    assert!(v["url"].as_str().unwrap().contains("/post2"), "{v}");
    assert_eq!(v["unsaved"], json!(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_unsupported_kind_unknown_id_and_folder() {
    let fx = Fx::start(vec![]).await;
    let chat = fx.call("get_request", fx.on_w(fx.w.chat)).await;
    assert_error(
        &chat,
        "mcp_server.kind_unsupported",
        Some(json!({"kind": "websocket"})),
    );
    let unknown = sendrook_model::Id::new();
    let r = fx.call("get_request", fx.on_w(unknown)).await;
    assert_error(
        &r,
        "mcp_server.not_found",
        Some(json!({"id": unknown.to_string()})),
    );
    let folder = fx.call("get_request", fx.on_w(fx.w.auth)).await;
    assert_error(
        &folder,
        "mcp_server.kind_unsupported",
        Some(json!({"kind": "folder"})),
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_untrusted_workspace_is_refused_before_asking() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let on_u = json!({"workspace": fx.u.root, "request_id": fx.u.post_json.to_string()});
    let r = fx
        .call("list_collections", json!({"workspace": fx.u.root}))
        .await;
    assert_error(&r, "workspace.trust_required", None);
    for tool in ["get_request", "send_request"] {
        let r = fx.call(tool, on_u.clone()).await;
        assert_error(&r, "workspace.trust_required", None);
    }
    assert!(fx.k.asks().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_revoked_trust_applies_to_the_next_call() {
    let fx = Fx::start(vec![]).await;
    fx.call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    let e = &fx.w.engine;
    let snap = e.user_settings_snapshot();
    let mut s = snap.settings;
    let w = fx.w.root.canonicalize().unwrap();
    (s.trusted_workspaces).retain(|t| Path::new(&t.root).canonicalize().ok() != Some(w.clone()));
    must(e.set_user_settings_checked(s, snap.revision));
    let r = fx
        .call("list_collections", json!({"workspace": fx.w.root}))
        .await;
    assert_error(&r, "workspace.trust_required", None);
    let v = fx.call_ok("list_workspaces", json!({})).await;
    assert!(
        !v.to_string().contains(&*fx.w.root.to_string_lossy()),
        "{v}"
    );
}

/// Starts `send_request` with `args` in a task; the JSON-RPC `result` when it ends.
fn spawn_send(fx: &Arc<Fx>, args: Value) -> tokio::task::JoinHandle<Value> {
    let fx = Arc::clone(fx);
    tokio::spawn(async move { fx.call("send_request", args).await })
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_nothing_is_sent_while_waiting() {
    let fx = Arc::new(Fx::start(vec![]).await);
    let call = spawn_send(&fx, fx.on_w(fx.w.post_json));
    fx.k.wait_asks(1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fx.s.hits(), 0);
    fx.k.answer(Decision::Allow);
    let r = call.await.unwrap();
    assert_eq!(r["structuredContent"]["status"], json!(200), "{r}");
    assert_eq!(fx.s.hits(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_one_ask_describes_the_send() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    fx.call("send_request", fx.on_w(fx.w.post_json)).await;
    let asks = fx.k.asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    let a = &asks[0];
    assert_eq!(a.client, CLIENT);
    assert_eq!(a.workspace, fx.w.root);
    assert_eq!(a.request_name, "Post JSON");
    assert_eq!(a.method.as_deref(), Some("POST"));
    assert_eq!(a.kind, RequestKind::Http);
    assert_eq!(a.environment.as_deref(), Some("Dev"));
    assert!(!a.unsaved);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_snippet_is_a_masked_curl() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    fx.call("send_request", fx.on_w(fx.w.post_json)).await;
    let snippet = fx.k.asks()[0].snippet.clone();
    assert!(snippet.starts_with("curl"), "{snippet}");
    assert!(snippet.contains("***"), "{snippet}");
    assert_no_secret(&snippet);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_chosen_environment_is_asked_and_used() {
    let fx = Fx::start(vec![Decision::Allow, Decision::Allow]).await;
    for env in [json!("Prod"), json!(fx.w.prod.to_string())] {
        let mut args = fx.on_w(fx.w.post_json);
        args["environment"] = env.clone();
        let r = fx.call("send_request", args).await;
        assert!(error_code(&r).starts_with("http."), "{env}: {r}");
    }
    for a in fx.k.asks() {
        assert_eq!(a.environment.as_deref(), Some("Prod"));
        assert!(a.snippet.contains("127.0.0.1:9"), "{}", a.snippet);
    }
    assert_eq!(fx.k.asks().len(), 2);
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_deny_never_reaches_the_server() {
    let fx = Fx::start(vec![Decision::Deny]).await;
    let r = fx.call("send_request", fx.on_w(fx.w.post_json)).await;
    assert_error(
        &r,
        "mcp_server.permission_denied",
        Some(json!({"request": "Post JSON"})),
    );
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_timeout_unavailable_busy_never_reach_the_server() {
    let fx = Fx::start(vec![
        Decision::Timeout { seconds: 45 },
        Decision::Unavailable,
        Decision::Busy,
    ])
    .await;
    let args = fx.on_w(fx.w.post_json);
    let r = fx.call("send_request", args.clone()).await;
    assert_error(
        &r,
        "mcp_server.permission_timeout",
        Some(json!({"request": "Post JSON", "seconds": "45"})),
    );
    let r = fx.call("send_request", args.clone()).await;
    assert_error(&r, "mcp_server.permission_unavailable", None);
    let r = fx.call("send_request", args).await;
    assert_error(&r, "mcp_server.busy", None);
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_g_unsupported_kind_is_never_asked() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let r = fx.call("send_request", fx.on_w(fx.w.chat)).await;
    assert_error(&r, "mcp_server.kind_unsupported", None);
    assert!(fx.k.asks().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_h_unsaved_draft_is_asked_and_sent() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let edit = RequestEdit::Url("{{base}}/echo?v=draft".into());
    must(fx.w.engine.edit_request(fx.w.echo, edit).await);
    let v = fx.call_ok("send_request", fx.on_w(fx.w.echo)).await;
    let a = &fx.k.asks()[0];
    assert!(a.unsaved);
    assert!(a.snippet.contains("v=draft"), "{}", a.snippet);
    let body: Value = serde_json::from_str(v["body"].as_str().unwrap()).unwrap();
    let query = body["query"].to_string();
    assert!(
        query.contains("v=draft") || query.contains(r#""v":"draft""#),
        "{query}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_i_unknown_environment_is_refused_before_asking() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let mut args = fx.on_w(fx.w.post_json);
    args["environment"] = json!("Nope");
    let r = fx.call("send_request", args).await;
    assert_error(&r, "mcp_server.not_found", Some(json!({"id": "Nope"})));
    assert!(fx.k.asks().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_allowed_send_returns_the_masked_answer() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let r = fx.call("send_request", fx.on_w(fx.w.post_json)).await;
    let v = &r["structuredContent"];
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    for k in [
        "status",
        "elapsed_ms",
        "url",
        "headers",
        "body",
        "body_size",
        "truncated",
        "binary",
        "content_type",
    ] {
        assert!(keys.contains(&k), "{k}: {v}");
    }
    assert!(!keys.contains(&"cancelled"), "{v}");
    assert_eq!(v["status"], json!(200));
    assert_eq!(v["truncated"], json!(false));
    assert_eq!(v["binary"], json!(false));
    assert_eq!(v["content_type"], "application/json");
    let body = v["body"].as_str().unwrap();
    assert!(body.contains("***") && !body.contains(JWT), "{body}");
    assert_eq!(fx.s.hits(), 1);
    assert_no_secret(&r.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_big_body_is_truncated_at_the_cap() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let v = fx.call_ok("send_request", fx.on_w(fx.w.big)).await;
    assert_eq!(v["truncated"], json!(true));
    assert_eq!(v["body_size"], json!(40960));
    assert!(v["body"].as_str().unwrap().len() <= 32768);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_binary_body_is_left_out() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let v = fx.call_ok("send_request", fx.on_w(fx.w.png)).await;
    assert_eq!(v["binary"], json!(true));
    assert_eq!(v["body_size"], json!(2000));
    assert!(v.get("body").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_server_gets_real_values_the_tool_hides_them() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(fx.w.dev),
        ..SendContext::default()
    };
    let plain = must(
        fx.w.engine
            .send_json(fx.w.echo, ctx, CancellationToken::new())
            .await,
    );
    let reflected = plain["response"]["body"]["text"].as_str().unwrap();
    for v in [SECRET, "k-header-1", "k-query-1"] {
        assert!(reflected.contains(v), "{v} not reflected:\n{reflected}");
    }
    let r = fx.call("send_request", fx.on_w(fx.w.echo)).await;
    assert_eq!(r["structuredContent"]["status"], json!(200), "{r}");
    let text = r.to_string();
    assert_no_secret(&text);
    assert!(text.contains("***"), "{text}");
    assert_eq!(fx.s.hits(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_cancelled_notification_drops_the_answer() {
    let fx = Fx::start(vec![]).await;
    let d = Arc::new(Dispatcher::new(
        Arc::clone(&fx.tools),
        ServerInfo {
            name: "sendrook".into(),
            version: "1".into(),
            instructions: None,
        },
        Box::new(sendrook_mcp_server::session_id),
    ));
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let (rd, wr) = tokio::io::split(theirs);
    let served = {
        let d = Arc::clone(&d);
        tokio::spawn(async move {
            d.serve_lines(BufReader::new(rd), wr, CancellationToken::new())
                .await
        })
    };
    let (out, mut input) = tokio::io::split(ours);
    let line = |v: Value| format!("{v}\n").into_bytes();
    let call = json!({"name": "send_request", "arguments": fx.on_w(fx.w.post_json)});
    input
        .write_all(&line(modern_body(7, "tools/call", call)))
        .await
        .unwrap();
    fx.k.wait_asks(1).await;
    let cancel = |id: u64| {
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
            "params": {"requestId": id}})
    };
    input.write_all(&line(cancel(7))).await.unwrap();
    until_cancelled(&fx).await;
    input.write_all(&line(cancel(99))).await.unwrap();
    input
        .write_all(&line(modern_body(8, "tools/list", json!({}))))
        .await
        .unwrap();
    input.shutdown().await.unwrap();
    drop(input);
    let mut lines = BufReader::new(out).lines();
    let mut ids = Vec::new();
    while let Ok(Some(l)) = tokio::time::timeout(WAIT, lines.next_line()).await.unwrap() {
        ids.push(serde_json::from_str::<Value>(&l).unwrap()["id"].clone());
    }
    assert_eq!(ids, [json!(8)]);
    served.await.unwrap().unwrap();
}

async fn until_cancelled(fx: &Fx) {
    super::support::until("K sees the cancel", Duration::from_secs(1), || {
        fx.k.saw_cancel()
    })
    .await;
}

fn last_outcome(fx: &Fx) -> McpOutcome {
    fx.server.activity().last().expect("a row").outcome.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_cancel_while_asking_reaches_the_asker() {
    let fx = Fx::start(vec![]).await;
    let cancel = CancellationToken::new();
    let cx = CallCx {
        client: CLIENT.into(),
        cancel: cancel.clone(),
    };
    let call = fx.tools.call("send_request", fx.on_w(fx.w.post_json), cx);
    let trigger = async {
        fx.k.wait_asks(1).await;
        cancel.cancel();
    };
    let (_, _) = tokio::time::timeout(WAIT, async { tokio::join!(call, trigger) })
        .await
        .expect("the call ends");
    assert!(fx.k.saw_cancel());
    assert_eq!(fx.s.hits(), 0);
    assert_eq!(last_outcome(&fx), McpOutcome::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_cancel_during_the_send_ends_it() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    let cancel = CancellationToken::new();
    let cx = CallCx {
        client: CLIENT.into(),
        cancel: cancel.clone(),
    };
    let start = Instant::now();
    let call = fx.tools.call("send_request", fx.on_w(fx.w.hang), cx);
    let trigger = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    };
    let (r, _) = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::join!(call, trigger)
    })
    .await
    .expect("ends within 2 s after the cancel");
    assert!(start.elapsed() < Duration::from_millis(2200));
    if let Ok(ToolResult {
        structured,
        is_error: false,
    }) = &r
    {
        assert!(structured.get("status").is_none(), "a result: {structured}");
    }
    assert_eq!(last_outcome(&fx), McpOutcome::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_d_closed_connection_cancels_the_call() {
    let fx = Fx::start(vec![]).await;
    let req = fx.modern(
        "tools/call",
        json!({"name": "send_request", "arguments": fx.on_w(fx.w.post_json)}),
    );
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", fx.port))
        .await
        .unwrap();
    tcp.write_all(&req.bytes()).await.unwrap();
    fx.k.wait_asks(1).await;
    drop(tcp);
    until_cancelled(&fx).await;
    assert_eq!(fx.s.hits(), 0);
}
