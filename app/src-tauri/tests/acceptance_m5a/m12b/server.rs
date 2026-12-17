//! The life of `McpServer`: listener on `127.0.0.1` only, restarts, port errors, stop;
//! its access token in the machine store; the activity ring; the connected client and
//! its status events.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-07.a | `ac07_a_new_or_disabled_server_is_off_without_listener` |
//! | AC-07.b | `ac07_b_enabled_server_listens_on_loopback` |
//! | AC-07.c | `ac07_c_same_settings_keep_the_listener` |
//! | AC-07.d | `ac07_d_new_port_moves_the_listener` |
//! | AC-07.e | `ac07_e_busy_port_is_an_error_status` |
//! | AC-07.f | `ac07_f_stop_frees_the_port_at_once` |
//! | AC-07.g | `ac07_g_error_status_is_retried_on_apply` |
//! | AC-10.a | `ac10_a_first_start_creates_the_token_in_the_store` |
//! | AC-10.b | `ac10_b_token_is_in_no_file` |
//! | AC-10.c | `ac10_c_token_survives_restart_and_a_new_server` |
//! | AC-10.d | `ac10_d_reset_token_rejects_the_old_one_at_once` |
//! | AC-10.e | `ac10_e_unavailable_store_is_an_error_without_listener` |
//! | AC-19.a | `ac19_a_a_call_adds_one_activity_row` |
//! | AC-19.b | `ac19_b_rows_carry_outcome_code_and_status` |
//! | AC-19.c | `ac19_c_ring_keeps_the_last_100` |
//! | AC-19.d | `ac19_d_subscribe_gets_one_event_per_row` |
//! | AC-19.e | `ac19_e_rows_hold_no_secret_and_start_empty` |
//! | AC-20.a | `ac20_a_client_name_comes_from_authenticated_requests` |
//! | AC-20.b | `ac20_b_rejected_request_does_not_set_the_client` |
//! | AC-20.c | `ac20_c_one_status_event_per_change` |
//!
//! Elsewhere: AC-20.d (client expiry under a paused tokio clock; this binary has no
//! tokio `test-util`): lib `service::`.

use std::fs;
use std::net::TcpListener as StdListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_mcp_server::{Activity, Decision, McpServer, McpServerEvent, NoAsker, Toolbox, Tools};
use sendrook_model::{McpOutcome, McpServerState, McpServerStatus};
use sendrook_storage::{MemoryStore, SecretStore, UnavailableStore};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::support::{CLIENT, Fx, SECRET, TOKEN_KEY, Ws, free_port, legacy_call, send, settings};

/// A server over a Toolbox with no workspace, on `store`.
fn bare(store: Arc<dyn SecretStore>) -> Arc<McpServer> {
    let act = Arc::new(Activity::new());
    let tools: Arc<dyn Tools> = Arc::new(Toolbox::new(
        Arc::new(Ws(Mutex::new(Vec::new()))),
        Arc::new(NoAsker),
        Arc::clone(&act),
    ));
    McpServer::new(tools, store, act)
}

fn mem() -> Arc<MemoryStore> {
    Arc::new(MemoryStore::default())
}

fn port_of(status: &McpServerStatus) -> u16 {
    let addr = status.addr.as_deref().expect("an address");
    addr.strip_prefix("127.0.0.1:")
        .unwrap_or_else(|| panic!("not loopback: {addr}"))
        .parse()
        .unwrap()
}

fn off() -> McpServerStatus {
    McpServerStatus {
        state: McpServerState::Off,
        port: 7731,
        addr: None,
        client: None,
        error: None,
    }
}

/// `tools/list` of the modern era from `client` with `token`.
async fn list_as(port: u16, token: &str, client: &str) -> u16 {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": client, "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}}}});
    let req = super::support::Req {
        method: "POST".into(),
        path: "/mcp".into(),
        headers: vec![
            ("Host".into(), format!("127.0.0.1:{port}")),
            ("Authorization".into(), format!("Bearer {token}")),
            ("Content-Type".into(), "application/json".into()),
            (
                "Accept".into(),
                "application/json, text/event-stream".into(),
            ),
            ("MCP-Protocol-Version".into(), "2026-07-28".into()),
            ("Mcp-Method".into(), "tools/list".into()),
        ],
        body: body.to_string().into_bytes(),
    };
    send(port, req).await.status
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_new_or_disabled_server_is_off_without_listener() {
    let server = bare(mem());
    assert_eq!(server.status(), off());
    assert_eq!(server.apply(&settings(false), Some(0)).await, off());
    assert_eq!(server.status(), off());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_enabled_server_listens_on_loopback() {
    let server = bare(mem());
    let status = server.apply(&settings(true), Some(0)).await;
    assert_eq!(status.state, McpServerState::Running, "{status:?}");
    assert_eq!(server.status(), status);
    let p = port_of(&status);
    assert_ne!(p, 0);
    let tcp = TcpStream::connect(("127.0.0.1", p)).await.unwrap();
    assert_eq!(tcp.peer_addr().unwrap().ip().to_string(), "127.0.0.1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_same_settings_keep_the_listener() {
    let fx = Fx::start(vec![]).await;
    let mut open = TcpStream::connect(("127.0.0.1", fx.port)).await.unwrap();
    let again = fx.server.apply(&settings(true), Some(0)).await;
    assert_eq!(port_of(&again), fx.port);
    let req = fx.modern("tools/list", json!({}));
    open.write_all(&req.bytes()).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), open.read_to_end(&mut raw))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(super::support::parse(&raw).status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_new_port_moves_the_listener() {
    let server = bare(mem());
    let old = port_of(&server.apply(&settings(true), Some(0)).await);
    let q = free_port().await;
    let status = server.apply(&settings(true), Some(q)).await;
    assert_eq!(status.addr, Some(format!("127.0.0.1:{q}")));
    assert!(TcpStream::connect(("127.0.0.1", q)).await.is_ok());
    assert!(TcpStream::connect(("127.0.0.1", old)).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_busy_port_is_an_error_status() {
    let held = StdListener::bind("127.0.0.1:0").unwrap();
    let h = held.local_addr().unwrap().port();
    let server = bare(mem());
    let given = settings(true);
    let status = server.apply(&given, Some(h)).await;
    assert_eq!(status.state, McpServerState::Error, "{status:?}");
    let err = status.error.expect("an error");
    assert_eq!(err.code, "mcp_server.port_in_use");
    assert_eq!(err.args.get("port"), Some(&h.to_string()));
    assert_eq!(given, settings(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_stop_frees_the_port_at_once() {
    let server = bare(mem());
    let p = port_of(&server.apply(&settings(true), Some(0)).await);
    server.stop().await;
    assert_eq!(server.status().state, McpServerState::Off);
    StdListener::bind(("127.0.0.1", p)).expect("port free after stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_error_status_is_retried_on_apply() {
    let held = StdListener::bind("127.0.0.1:0").unwrap();
    let h = held.local_addr().unwrap().port();
    let server = bare(mem());
    assert_eq!(
        server.apply(&settings(true), Some(h)).await.state,
        McpServerState::Error
    );
    drop(held);
    let status = server.apply(&settings(true), Some(h)).await;
    assert_eq!(status.state, McpServerState::Running, "{status:?}");
    assert_eq!(status.addr, Some(format!("127.0.0.1:{h}")));
}

fn is_token(t: &str) -> bool {
    t.len() == 43
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_first_start_creates_the_token_in_the_store() {
    let store = mem();
    assert_eq!(store.get(TOKEN_KEY).unwrap(), None);
    let server = bare(Arc::clone(&store) as Arc<dyn SecretStore>);
    server.apply(&settings(true), Some(0)).await;
    let saved = store.get(TOKEN_KEY).unwrap().expect("token saved");
    assert!(is_token(&saved), "{saved}");
    assert_eq!(server.token().await.unwrap(), saved);
}

fn files_holding(dir: &Path, needle: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_holding(&path, needle, out);
        } else if let Ok(bytes) = fs::read(&path)
            && String::from_utf8_lossy(&bytes).contains(needle)
        {
            out.push(path.display().to_string());
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_token_is_in_no_file() {
    let fx = Fx::start(vec![]).await;
    fx.call("list_workspaces", json!({})).await;
    let settings_json = fs::read_to_string(fx.m.settings_file()).unwrap_or_default();
    assert!(!settings_json.contains(&fx.token));
    let mut found = Vec::new();
    files_holding(&fx.m.base, &fx.token, &mut found);
    assert!(found.is_empty(), "{found:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_token_survives_restart_and_a_new_server() {
    let store = mem();
    let server = bare(Arc::clone(&store) as Arc<dyn SecretStore>);
    server.apply(&settings(true), Some(0)).await;
    let first = server.token().await.unwrap();
    server.stop().await;
    server.apply(&settings(true), Some(0)).await;
    assert_eq!(server.token().await.unwrap(), first);
    let other = bare(Arc::clone(&store) as Arc<dyn SecretStore>);
    other.apply(&settings(true), Some(0)).await;
    assert_eq!(other.token().await.unwrap(), first);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_reset_token_rejects_the_old_one_at_once() {
    let fx = Fx::start(vec![]).await;
    let addr = fx.server.status().addr;
    let new = fx.server.reset_token().await.unwrap();
    assert_ne!(new, fx.token);
    assert!(is_token(&new), "{new}");
    assert_eq!(fx.store.get(TOKEN_KEY).unwrap(), Some(new.clone()));
    assert_eq!(list_as(fx.port, &fx.token, CLIENT).await, 401);
    assert_eq!(list_as(fx.port, &new, CLIENT).await, 200);
    assert_eq!(fx.server.status().addr, addr);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_unavailable_store_is_an_error_without_listener() {
    let server = bare(Arc::new(UnavailableStore));
    let status = server.apply(&settings(true), Some(0)).await;
    assert_eq!(status.state, McpServerState::Error, "{status:?}");
    assert_eq!(
        status.error.as_ref().map(|e| e.code.as_str()),
        Some("mcp_server.token_unavailable")
    );
    assert_eq!(status.addr, None);
    let e = server.token().await.unwrap_err();
    assert_eq!(e.code(), "mcp_server.token_unavailable");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_a_call_adds_one_activity_row() {
    let fx = Fx::start(vec![]).await;
    fx.call_ok("list_collections", json!({"workspace": fx.w.root}))
        .await;
    let rows = fx.server.activity();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let r = &rows[0];
    assert_eq!(r.client, CLIENT);
    assert_eq!(r.tool, "list_collections");
    assert_eq!(r.workspace, Some(fx.w.root.display().to_string()));
    assert_eq!(r.request, None);
    assert_eq!(r.outcome, McpOutcome::Ok);
    assert_eq!(r.code, None);
    assert_eq!(r.status, None);
    assert!(r.at_ms > 0);
    fx.call_ok("list_workspaces", json!({})).await;
    let rows = fx.server.activity();
    assert!(rows[1].seq > rows[0].seq, "{rows:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_rows_carry_outcome_code_and_status() {
    let fx = Fx::start(vec![
        Decision::Allow,
        Decision::Deny,
        Decision::Timeout { seconds: 45 },
    ])
    .await;
    let send = fx.on_w(fx.w.post_json);
    for _ in 0..3 {
        fx.call("send_request", send.clone()).await;
    }
    fx.call("list_collections", json!({"workspace": fx.u.root}))
        .await;
    let rows = fx.server.activity();
    assert_eq!(rows.len(), 4, "{rows:?}");
    let allowed = &rows[0];
    assert_eq!(allowed.tool, "send_request");
    assert_eq!(allowed.request.as_deref(), Some("Post JSON"));
    assert_eq!(allowed.outcome, McpOutcome::Ok);
    assert_eq!(allowed.status, Some(200));
    assert_eq!(rows[1].outcome, McpOutcome::Denied);
    assert_eq!(
        rows[1].code.as_deref(),
        Some("mcp_server.permission_denied")
    );
    assert_eq!(rows[1].status, None);
    assert_eq!(rows[2].outcome, McpOutcome::Timeout);
    assert_eq!(rows[3].outcome, McpOutcome::Error);
    assert_eq!(rows[3].code.as_deref(), Some("workspace.trust_required"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_ring_keeps_the_last_100() {
    let fx = Fx::start(vec![]).await;
    let mut seqs = Vec::new();
    for _ in 0..105 {
        fx.call("list_workspaces", json!({})).await;
        seqs.push(fx.server.activity().last().unwrap().seq);
    }
    let rows = fx.server.activity();
    assert_eq!(rows.len(), 100);
    assert_eq!(rows[0].seq, seqs[5]);
    assert_eq!(rows[99].seq, seqs[104]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_subscribe_gets_one_event_per_row() {
    let fx = Fx::start(vec![]).await;
    let mut events = fx.server.subscribe();
    for _ in 0..3 {
        fx.call("list_workspaces", json!({})).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut got = Vec::new();
    while let Ok(e) = events.try_recv() {
        if let McpServerEvent::Activity(a) = e {
            got.push(a);
        }
    }
    assert_eq!(got, fx.server.activity());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_rows_hold_no_secret_and_start_empty() {
    let fx = Fx::start(vec![Decision::Allow]).await;
    fx.call("send_request", fx.on_w(fx.w.echo)).await;
    fx.call("get_request", fx.on_w(fx.w.post_json)).await;
    let text = serde_json::to_string(&fx.server.activity()).unwrap();
    assert!(!text.contains(SECRET), "{text}");
    assert!(bare(mem()).activity().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_client_name_comes_from_authenticated_requests() {
    let fx = Fx::start(vec![]).await;
    fx.call("list_workspaces", json!({})).await;
    assert_eq!(fx.server.status().client.as_deref(), Some(CLIENT));
    let (_, sid) = fx.initialize("2025-06-18", "legacy-client").await;
    let sid = sid.unwrap();
    let r = fx
        .send(fx.in_session(
            &sid,
            "2025-06-18",
            &legacy_call(2, "list_workspaces", json!({})),
        ))
        .await;
    assert_eq!(r.status, 200);
    assert_eq!(fx.server.status().client.as_deref(), Some("legacy-client"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_rejected_request_does_not_set_the_client() {
    let fx = Fx::start(vec![]).await;
    fx.call("list_workspaces", json!({})).await;
    assert_eq!(list_as(fx.port, "wrong", "intruder").await, 401);
    assert_eq!(fx.server.status().client.as_deref(), Some(CLIENT));
}

fn statuses(rx: &mut tokio::sync::broadcast::Receiver<McpServerEvent>) -> Vec<McpServerStatus> {
    let mut out = Vec::new();
    while let Ok(e) = rx.try_recv() {
        if let McpServerEvent::Status(s) = e {
            out.push(s);
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_one_status_event_per_change() {
    let server = bare(mem());
    let mut rx = server.subscribe();
    let running = server.apply(&settings(true), Some(0)).await;
    assert_eq!(statuses(&mut rx), std::slice::from_ref(&running));
    server.apply(&settings(true), Some(0)).await;
    assert!(statuses(&mut rx).is_empty());
    let (p, token) = (port_of(&running), server.token().await.unwrap());
    assert_eq!(list_as(p, &token, CLIENT).await, 200);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let got = statuses(&mut rx);
    assert_eq!(got, [server.status()]);
    assert_eq!(got[0].client.as_deref(), Some(CLIENT));
    assert_eq!(list_as(p, &token, CLIENT).await, 200);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(statuses(&mut rx).is_empty());
    server.stop().await;
    let got = statuses(&mut rx);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].state, McpServerState::Off);
}
