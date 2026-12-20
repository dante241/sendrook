//! Several windows over one app: Rust-created windows, per-window bootstrap,
//! tab ownership and targeted events, tab detach transfers, per-window local
//! state in `local.yaml`, and the link opener.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::Manager;

use crate::m2::{
    Harness, Reply, Window, crate_dir, err, harness, invoke, new_id, ok, on_window, send, serve,
    set_url, start_send, wait_terminal, workspace,
};

fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
}

fn is_window_label(label: &str) -> bool {
    label.strip_prefix("workspace-").is_some_and(is_ulid)
}

fn route(path: &str) -> Reply {
    match path {
        "/slow" => Reply::json(r#"{"slow":true}"#).delayed(Duration::from_secs(2)),
        _ => Reply::json(r#"{"ok":true}"#),
    }
}

fn label_of(w: &Window) -> String {
    w.label().to_string()
}

fn local_state(tab: &str, request: &str) -> Value {
    json!({
        "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
        "active_tab": tab,
        "secondary_tab": null,
        "focused_pane": "primary"
    })
}

fn text_page(w: &Window, tab: &str) -> Result<Value, Value> {
    invoke(
        w,
        "response_text",
        json!({ "tabId": tab, "mode": "Raw", "start": 0, "count": 10 }),
    )
}

// ---------------------------------------------------------------- window creation

#[test]
fn workspace_windows_get_server_generated_labels_and_the_main_window_shape() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let receipt = h.ok(
        "window_open",
        json!({ "target": { "type": "workspace", "path": ws.dir.path() } }),
    );
    let label = receipt["label"].as_str().unwrap();
    assert!(is_window_label(label), "{label}");
    assert_eq!(h.window(label).label(), label);

    // MockRuntime ignores window geometry: the shared builder must state it.
    let src = fs::read_to_string(crate_dir().join("src/windows.rs")).unwrap();
    assert!(
        src.contains("min_size: (800.0, 500.0)"),
        "secondary windows keep min 800x500"
    );
    assert!(
        src.contains(".visible(false)"),
        "secondary windows start hidden"
    );
}

#[test]
fn request_windows_bind_to_the_callers_workspace_with_one_tab() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let w2 = h.open_request_window(&h.main, &ws.request);
    let boot = ok(&w2, "window_bootstrap", json!({}));
    let tabs = boot["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0]["request_id"], json!(ws.request));
    assert_ne!(
        tabs[0]["tab_id"],
        json!(ws.request),
        "tab ids are not request ids"
    );
    assert_eq!(
        ok(&w2, "request_get", json!({ "id": ws.request }))["request"]["id"],
        json!(ws.request)
    );

    let e = h.err(
        "window_open",
        json!({ "target": { "type": "request", "request_id": new_id() } }),
    );
    assert_eq!(e["code"], "engine.not_found");
}

#[test]
fn bootstrap_describes_the_calling_window_only() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let main = h.ok("window_bootstrap", json!({}));
    assert_eq!(main["label"], "main");
    assert_eq!(main["window_key"], "main");
    assert_eq!(main["settings"], h.ok("settings_get", json!({})));

    let w2 = h.open_workspace_window(&h.main, ws.dir.path());
    let boot = ok(&w2, "window_bootstrap", json!({}));
    assert_eq!(boot["label"], json!(label_of(&w2)));
    let key = boot["window_key"].as_str().unwrap();
    assert!(key.strip_prefix("w-").is_some_and(is_ulid), "{key}");
    let path = std::path::PathBuf::from(boot["workspace"].as_str().unwrap());
    assert_eq!(path.canonicalize().unwrap(), ws.root());
    for field in ["tabs", "active_tab", "secondary_tab", "settings"] {
        assert!(boot.get(field).is_some(), "{field} missing: {boot}");
    }
}

#[test]
fn commands_from_webviews_outside_the_allowlist_are_rejected() {
    let h = harness();
    let evil = tauri::WebviewWindowBuilder::new(&*h.app, "evil", Default::default())
        .build()
        .unwrap();
    assert!(invoke(&evil, "settings_get", json!({})).is_err());
    assert!(invoke(&evil, "window_bootstrap", json!({})).is_err());
    assert!(invoke(&h.main, "settings_get", json!({})).is_ok());
}

// ---------------------------------------------------------------- ownership and events

struct Two {
    h: Harness,
    ws: crate::m2::Ws,
    w2: Window,
    base: String,
}

fn two_windows() -> Two {
    let base = serve(route);
    let h = harness();
    let ws = workspace(&h.main, &format!("{base}/ok"));
    let w2 = h.open_request_window(&h.main, &ws.request);
    Two { h, ws, w2, base }
}

#[test]
fn responses_are_delivered_only_to_the_window_that_sent() {
    let t = two_windows();
    let tab = new_id();
    let on_w2 = on_window(&t.w2, &format!("response://{tab}"));
    let done = send(&t.h.main, &tab, &t.ws.request);
    assert!(done.get("Completed").is_some(), "{done}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        on_w2.len(),
        0,
        "the other window received {:?}",
        on_w2.all()
    );
}

#[test]
fn other_windows_cannot_cancel_read_or_close_a_foreign_tab() {
    let t = two_windows();
    let tab = new_id();
    send(&t.h.main, &tab, &t.ws.request);
    for (cmd, args) in [
        ("request_cancel", json!({ "tabId": tab })),
        (
            "response_text",
            json!({ "tabId": tab, "mode": "Raw", "start": 0, "count": 10 }),
        ),
        ("response_close", json!({ "tabId": tab })),
    ] {
        assert_eq!(
            err(&t.w2, cmd, args)["code"],
            "window.tab_not_owned",
            "{cmd}"
        );
    }
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "owner still reads its tab"
    );
}

#[test]
fn workspace_change_events_reach_only_windows_bound_to_that_workspace() {
    let h = harness();
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let b = workspace(&h.main, "http://127.0.0.1:9/");
    h.ok("workspace_open", json!({ "path": a.dir.path() }));
    let on_b = h.open_workspace_window(&h.main, b.dir.path());
    let also_a = h.open_request_window(&h.main, &a.request);
    std::thread::sleep(Duration::from_millis(500));

    let main_ev = on_window(&h.main, "workspace://changed");
    let a_ev = on_window(&also_a, "workspace://changed");
    let b_ev = on_window(&on_b, "workspace://changed");
    let req = std::path::PathBuf::from(
        h.ok("item_path", json!({ "id": a.request }))
            .as_str()
            .unwrap(),
    );
    let text = fs::read_to_string(&req).unwrap();
    fs::write(
        &req,
        text.replace("http://127.0.0.1:9/", "http://127.0.0.1:9/external"),
    )
    .unwrap();

    assert!(!main_ev.wait(1, Duration::from_secs(10)).is_empty());
    assert!(!a_ev.wait(1, Duration::from_secs(10)).is_empty());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        b_ev.len(),
        0,
        "workspace B's window received {:?}",
        b_ev.all()
    );
}

#[test]
fn one_request_sent_from_two_windows_runs_independently() {
    let t = two_windows();
    set_url(&t.h.main, &t.ws.request, &format!("{}/slow", t.base));
    let (t1, t2) = (new_id(), new_id());
    let ev1 = start_send(&t.h.main, &t1, &t.ws.request);
    let ev2 = start_send(&t.w2, &t2, &t.ws.request);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        ok(&t.h.main, "request_cancel", json!({ "tabId": t1 })),
        json!(true)
    );
    assert_eq!(
        wait_terminal(&ev1, Duration::from_secs(10)),
        json!("Cancelled")
    );
    let done = wait_terminal(&ev2, Duration::from_secs(10));
    assert_eq!(done["Completed"]["status"], 200, "{done}");
}

#[test]
fn windows_on_one_workspace_share_the_engine_draft() {
    let t = two_windows();
    ok(
        &t.h.main,
        "request_edit",
        json!({ "id": t.ws.request, "edit": { "Url": "http://draft.example/" } }),
    );
    let seen = ok(&t.w2, "request_get", json!({ "id": t.ws.request }));
    assert_eq!(seen["request"]["url"], "http://draft.example/");
    assert_eq!(seen["dirty"], true);
}

#[test]
fn each_window_keeps_its_own_workspace_binding() {
    let h = harness();
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let b = workspace(&h.main, "http://127.0.0.1:9/");
    h.ok("workspace_open", json!({ "path": a.dir.path() }));
    let w2 = h.open_workspace_window(&h.main, b.dir.path());
    let root = |tree: &Value| {
        std::path::PathBuf::from(tree["root"].as_str().unwrap())
            .canonicalize()
            .unwrap()
    };
    assert_eq!(root(&h.ok("workspace_tree", json!({}))), a.root());
    assert_eq!(root(&ok(&w2, "workspace_tree", json!({}))), b.root());

    let c = tempfile::tempdir().unwrap();
    h.ok(
        "workspace_create",
        json!({ "parent": c.path(), "name": "C", "template": "Empty", "git": false, "gitignore": false }),
    );
    assert_eq!(
        root(&h.ok("workspace_tree", json!({}))),
        c.path().join("C").canonicalize().unwrap()
    );
    assert_eq!(root(&ok(&w2, "workspace_tree", json!({}))), b.root());
}

// ---------------------------------------------------------------- detach

#[test]
fn detach_hands_the_tab_over_only_when_the_target_is_ready() {
    let t = two_windows();
    let tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&tab, &t.ws.request) }),
    );
    let view = crate::m2::completed(&send(&t.h.main, &tab, &t.ws.request));
    let detached = on_window(&t.h.main, "window://detached");

    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let label = receipt["label"].as_str().unwrap().to_string();
    assert!(is_window_label(&label), "{receipt}");
    assert!(receipt["transfer_id"].is_string());
    let target = t.h.window(&label);
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "source owns the tab until ready"
    );
    assert_eq!(
        text_page(&target, &tab).unwrap_err()["code"],
        "window.tab_not_owned"
    );

    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(transfer["tab"]["tab_id"], json!(tab));
    assert_eq!(transfer["tab"]["request_id"], json!(t.ws.request));
    assert_eq!(transfer["response"]["snapshot_id"], view["snapshot_id"]);
    let got = detached.wait(1, Duration::from_secs(5));
    assert_eq!(got.first(), Some(&json!({ "tab_id": tab })));
    assert!(text_page(&target, &tab).is_ok());
    assert_eq!(
        text_page(&t.h.main, &tab).unwrap_err()["code"],
        "window.tab_not_owned"
    );
}

#[test]
fn a_tab_with_a_send_in_flight_cannot_be_detached() {
    let t = two_windows();
    set_url(&t.h.main, &t.ws.request, &format!("{}/slow", t.base));
    let tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&tab, &t.ws.request) }),
    );
    let ev = start_send(&t.h.main, &tab, &t.ws.request);
    let windows_before = t.h.app.webview_windows().len();
    let e = err(&t.h.main, "window_detach", json!({ "tabId": tab }));
    assert_eq!(e["code"], "window.transfer_failed");
    assert_eq!(
        t.h.app.webview_windows().len(),
        windows_before,
        "no window was created"
    );
    wait_terminal(&ev, Duration::from_secs(10));
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "source still owns the tab"
    );
}

#[test]
fn transfers_are_bound_to_their_target_and_expire() {
    let t = two_windows();
    let tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&tab, &t.ws.request) }),
    );
    send(&t.h.main, &tab, &t.ws.request);
    assert_eq!(
        err(&t.w2, "window_detach", json!({ "tabId": tab }))["code"],
        "window.tab_not_owned"
    );

    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let wrong = err(
        &t.w2,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(wrong["code"], "window.transfer_failed");

    let target = t.h.window(receipt["label"].as_str().unwrap());
    std::thread::sleep(Duration::from_millis(10_500));
    let late = err(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(late["code"], "window.transfer_expired");
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "source keeps the tab after expiry"
    );
    assert!(
        invoke(&target, "window_bootstrap", json!({})).is_err(),
        "the expired target is released (its window is destroyed)"
    );
}

// ---------------------------------------------------------------- local state

fn local_yaml(ws: &crate::m2::Ws) -> String {
    fs::read_to_string(ws.file(".sendrook/local.yaml")).unwrap()
}

fn top_level_keys(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('-') && l.contains(':'))
        .map(|l| l.split(':').next().unwrap().to_string())
        .collect()
}

#[test]
fn legacy_open_tabs_migrate_into_the_main_window_entry() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let r1 = ws.request.clone();
    fs::create_dir_all(ws.file(".sendrook")).unwrap();
    fs::write(
        ws.file(".sendrook/local.yaml"),
        format!("open_tabs:\n- id: {r1}\n  pinned: true\nactive_tab: {r1}\nx-local: keep\n"),
    )
    .unwrap();
    h.ok("workspace_open", json!({ "path": ws.dir.path() }));
    let state = h.ok("workspace_local_get", json!({}));
    assert_eq!(
        state["tabs"],
        json!([{ "tab_id": r1, "request_id": r1, "pinned": true }])
    );
    assert_eq!(state["active_tab"], json!(r1));

    h.ok("workspace_local_set", json!({ "state": state }));
    let text = local_yaml(&ws);
    let keys = top_level_keys(&text);
    assert!(keys.contains(&"windows".to_string()), "{text}");
    assert!(
        !keys.contains(&"open_tabs".to_string()) && !keys.contains(&"active_tab".to_string()),
        "{text}"
    );
    assert!(text.contains("x-local: keep"));
}

#[test]
fn each_window_writes_only_its_own_local_entry() {
    let t = two_windows();
    let main_tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&main_tab, &t.ws.request) }),
    );
    let before_main = ok(&t.h.main, "workspace_local_get", json!({}));
    let w2_tab = new_id();
    ok(
        &t.w2,
        "workspace_local_set",
        json!({ "state": local_state(&w2_tab, &t.ws.request) }),
    );
    assert_eq!(ok(&t.h.main, "workspace_local_get", json!({})), before_main);
    assert_eq!(
        ok(&t.w2, "workspace_local_get", json!({}))["active_tab"],
        json!(w2_tab)
    );
    let text = local_yaml(&t.ws);
    assert!(text.contains(&main_tab) && text.contains(&w2_tab), "{text}");
}

#[test]
fn new_secondary_windows_get_fresh_keys_and_only_the_requested_tab() {
    let t = two_windows();
    let w3 = t.h.open_request_window(&t.h.main, &t.ws.request);
    let b2 = ok(&t.w2, "window_bootstrap", json!({}));
    let b3 = ok(&w3, "window_bootstrap", json!({}));
    assert_ne!(b2["window_key"], b3["window_key"]);
    assert_ne!(b3["window_key"], "main");
    assert_eq!(b3["tabs"].as_array().unwrap().len(), 1);
    assert_eq!(b3["active_tab"], b3["tabs"][0]["tab_id"]);
}

#[test]
fn the_active_environment_stays_at_workspace_level() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let env = new_id();
    fs::create_dir_all(ws.file(".sendrook")).unwrap();
    fs::write(
        ws.file(".sendrook/local.yaml"),
        format!("active_env: {env}\n"),
    )
    .unwrap();
    h.ok("workspace_open", json!({ "path": ws.dir.path() }));
    let state = h.ok("workspace_local_get", json!({}));
    assert!(
        state.get("active_env").is_none(),
        "window state carries no environment: {state}"
    );
    h.ok(
        "workspace_local_set",
        json!({ "state": local_state(&new_id(), &ws.request) }),
    );
    let text = local_yaml(&ws);
    assert!(
        text.lines().any(|l| l == format!("active_env: {env}")),
        "{text}"
    );
}

#[test]
fn closing_main_leaves_secondary_windows_working() {
    let t = two_windows();
    ok(&t.h.main, "window_close", json!({}));
    std::thread::sleep(Duration::from_millis(200));
    assert!(invoke(&t.w2, "workspace_tree", json!({})).is_ok());
    assert!(invoke(&t.w2, "request_get", json!({ "id": t.ws.request })).is_ok());
}

#[test]
fn local_state_writes_are_byte_stable() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let state = local_state(&new_id(), &ws.request);
    h.ok("workspace_local_set", json!({ "state": state }));
    let first = fs::read(ws.file(".sendrook/local.yaml")).unwrap();
    assert!(first.ends_with(b"\n") && !first.contains(&b'\r'));
    h.ok("workspace_open", json!({ "path": ws.dir.path() }));
    let again = h.ok("workspace_local_get", json!({}));
    h.ok("workspace_local_set", json!({ "state": again }));
    assert_eq!(fs::read(ws.file(".sendrook/local.yaml")).unwrap(), first);
}

mod engine_level {
    use super::*;
    use sendrook_engine::{EngineShared, SharedOptions, WorkspaceRegistry};
    use sendrook_model::WindowLocalState;

    fn state(tab: &str, request: &str) -> WindowLocalState {
        serde_json::from_value(local_state(tab, request)).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_session_keeps_only_the_main_window_entry_and_removal_is_idempotent() {
        let shared =
            EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
        let reg = WorkspaceRegistry::new(shared);
        let dir = tempfile::tempdir().unwrap();
        let e = reg
            .create(
                dir.path(),
                "Local",
                sendrook_model::WorkspaceTemplate::Empty,
                sendrook_engine::CreateOptions::default(),
            )
            .await
            .unwrap()
            .0;
        let (coll, _) = e
            .create_item(
                sendrook_model::ParentRef::Workspace,
                sendrook_model::NewItem::Collection,
                "C",
                None,
            )
            .await
            .unwrap();
        let (req, _) = e
            .create_item(
                sendrook_model::ParentRef::Collection(coll),
                sendrook_model::NewItem::Request,
                "R",
                None,
            )
            .await
            .unwrap();
        let req = req.to_string();
        drop(e);
        let local = dir.path().join(".sendrook/local.yaml");
        let stale_key = format!("w-{}", new_id());
        fs::create_dir_all(local.parent().unwrap()).unwrap();
        fs::write(
            &local,
            format!(
                "windows:\n  main:\n    tabs: []\n    active_tab: null\n    secondary_tab: null\n    focused_pane: primary\n  {stale_key}:\n    tabs: []\n    active_tab: null\n    secondary_tab: null\n    focused_pane: primary\nx-extra: keep\n"
            ),
        )
        .unwrap();

        let e = reg.open(dir.path()).await.unwrap().0;
        e.set_window_local("main", state("t-main", &req))
            .await
            .unwrap();
        let text = fs::read_to_string(&local).unwrap();
        assert!(
            text.contains("main:") && !text.contains(&stale_key),
            "{text}"
        );
        assert!(text.contains("x-extra: keep"));

        e.set_window_local("w-secondary", state("t-2", &req))
            .await
            .unwrap();
        assert!(fs::read_to_string(&local).unwrap().contains("w-secondary"));
        e.remove_window_local("w-secondary").await.unwrap();
        let after = fs::read(&local).unwrap();
        assert!(!String::from_utf8_lossy(&after).contains("w-secondary"));
        e.remove_window_local("w-never-existed").await.unwrap();
        assert_eq!(
            fs::read(&local).unwrap(),
            after,
            "removing an unknown key leaves the file alone"
        );
        // `WindowLocalState` omits `None` fields when serialized (bindings.ts:
        // `secondary_tab?: string`), so compare typed values rather than JSON with nulls.
        assert_eq!(e.window_local("main").await.unwrap(), state("t-main", &req));
    }
}

// ---------------------------------------------------------------- links

#[test]
fn only_http_and_https_links_are_opened() {
    let h = harness();
    for url in ["javascript:x", "file:///etc/passwd", "not a url"] {
        let e = h.err("app_open_link", json!({ "url": url }));
        assert_eq!(e["code"], "app.invalid_link", "{url}");
    }
}
