//! The LoadTest window (AC-07.a–e), `monitor_show_run` onto it (AC-16.d) and the native
//! Request menu entry (AC-08.e).

use std::collections::BTreeSet;
use std::thread;
use std::time::Duration;

use sendrook_app::menu::{MenuEntry, labels};
use sendrook_model::Id;
use serde_json::{Value, json};

use super::support::*;

const LOADTEST_PERMISSIONS: [&str; 32] = [
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "dialog:allow-save",
    "allow-app-info",
    "allow-settings-get",
    "allow-env-list",
    "allow-workspace-dirty",
    "allow-run-plan",
    "allow-load-check",
    "allow-load-start",
    "allow-load-cancel",
    "allow-load-report-name",
    "allow-load-export",
    "allow-load-report-list",
    "allow-load-report-open",
    "allow-load-test-list",
    "allow-load-test-save",
    "allow-load-test-delete",
    "allow-monitor-list",
    "allow-monitor-save",
    "allow-monitor-delete",
    "allow-monitor-mute",
    "allow-monitor-show-run",
    "allow-run-history-list",
    "allow-run-history-get",
    "allow-window-open",
    "allow-window-run-command",
    "allow-window-close",
    "allow-workspace-relative-path",
    "allow-workspace-tree",
];

fn capability(file: &str) -> Value {
    serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

/// A second main window with its own `ops-api` copy open and trusted.
fn other_main(fx: &OpsFx) -> (OpsDir, Window) {
    let other = ops_dir(&fx.server.base);
    let opened = ok(
        &fx.main,
        "window_open",
        json!({ "target": { "type": "workspace", "path": other.root() } }),
    );
    let w = window_of(&fx.app, opened["label"].as_str().unwrap());
    ok(&w, "workspace_trust_set", json!({ "decision": "trust" }));
    (other, w)
}

#[test]
fn ac07_a_open_makes_a_loadtest_window_of_the_callers_engine() {
    let fx = ops_fx();
    let label = open_loadtest(&fx.main, Some(fx.ws.orders), "load");
    assert!(is_loadtest_label(&label), "{label}");
    let w = window_of(&fx.app, &label);
    let url = w.url().unwrap().to_string();
    assert!(url.contains("view=loadtest"), "{url}");
    assert!(
        url.contains(&format!("target=item%3A{}", fx.ws.orders)),
        "{url}"
    );
    assert!(url.contains("section=load"), "{url}");
    let envs = ok(&w, "env_list", json!({}));
    assert!(envs.to_string().contains("Production"), "{envs}");
    let open = serde_json::from_value(open_arg(Some(fx.ws.orders), "load")).unwrap();
    let spec = sendrook_app::windows::WindowSpec::load_test(&label, &open);
    assert_eq!(
        (spec.size, spec.min_size),
        ((1280.0, 800.0), (900.0, 560.0))
    );
}

#[test]
fn ac07_b_second_open_reuses_the_window_other_engine_gets_its_own() {
    let fx = ops_fx();
    let label = open_loadtest(&fx.main, Some(fx.ws.orders), "load");
    let w = window_of(&fx.app, &label);
    let opens = on_window(&w, "loadtest://open");
    let again = ok(
        &fx.main,
        "window_open_load_test",
        json!({ "open": open_arg(Some(fx.ws.me), "monitors") }),
    );
    assert_eq!(again, json!(label));
    assert_eq!(loadtest_labels(&fx.app), std::slice::from_ref(&label));
    let got = settled(&opens);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0], open_arg(Some(fx.ws.me), "monitors"));

    let (_other, w2) = other_main(&fx);
    let second = open_loadtest(&w2, None, "load");
    assert!(is_loadtest_label(&second), "{second}");
    assert_ne!(second, label);
}

#[test]
fn ac07_c_loadtest_is_not_main_and_closes_with_the_last_main_window() {
    let fx = ops_fx();
    let label = open_loadtest(&fx.main, Some(fx.ws.slow), "load");
    assert!(!label.starts_with("workspace-") && !label.starts_with("runner-"));
    let w = window_of(&fx.app, &label);
    // The LoadTest capability (pinned in contract.rs) has no `window_has_main`, so the
    // check asks from Settings, a window that holds it. MockRuntime keeps
    // closed windows registered, so the answer once main closed is not observable here.
    ok(&fx.main, "window_open_settings", json!({ "section": null }));
    let settings = window_of(&fx.app, "settings");
    let has_main = ok(&settings, "window_has_main", json!({}));
    assert_eq!(
        has_main,
        json!(true),
        "the main window of the engine is open"
    );
    let id = run_id();
    let events = on_window(&w, &format!("load://{id}"));
    ok(
        &w,
        "load_start",
        json!({ "runId": id, "target": item(fx.ws.slow), "spec": spec("1", "", "30s", "0", Some("Staging")) }),
    );
    fx.server.wait_path("/slow");
    ok(&fx.main, "window_close", json!({}));
    // MockRuntime never reports a destroyed window (no event, label kept registered);
    // a closed window is one the app released: its commands no longer find a binding.
    assert!(gone(&w), "LoadTest window left open");
    let start = std::time::Instant::now();
    let end = loop {
        let got = events.lock().unwrap().clone();
        if let Some(end) = got
            .iter()
            .find_map(|e| e.get("Completed").or(e.get("Failed")))
        {
            break end.clone();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no end: {got:?}");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(end["cancelled"], true, "the load ended cancelled: {end}");
    thread::sleep(Duration::from_millis(1500));
    let before = fx.server.count_path("/slow");
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(
        fx.server.count_path("/slow"),
        before,
        "the load kept sending"
    );
}

#[test]
fn ac07_c_window_has_main_does_not_count_a_loadtest_window() {
    // MockRuntime keeps closed windows registered, so the app starts with no main window
    // instead: only Settings and a LoadTest window.
    use sendrook_app::windows::{WindowSpec, build_window};
    use tauri::Manager;
    let data = tempfile::tempdir().unwrap();
    let options = sendrook_app::AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: None,
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
            sendrook_storage::MemoryStore::default(),
        )),
    };
    let context = tauri::test::mock_context(tauri::test::noop_assets());
    let app = sendrook_app::build_app(tauri::test::mock_builder(), options)
        .build(context)
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    assert!(app.get_webview_window("main").is_none());
    let settings = tauri::WebviewWindowBuilder::new(&*app, "settings", Default::default())
        .build()
        .unwrap();
    let open = serde_json::from_value(open_arg(None, "load")).unwrap();
    let label = format!("loadtest-{}", Id::new());
    build_window(app.handle(), WindowSpec::load_test(&label, &open)).unwrap();
    assert!(app.get_webview_window(&label).is_some());
    assert_eq!(ok(&settings, "window_has_main", json!({})), json!(false));
}

#[test]
fn ac07_d_capability_is_loadtest_only_with_the_pinned_set() {
    let lt = capability("loadtest.json");
    assert_eq!(strings(&lt["windows"]), ["loadtest-*"]);
    let got: BTreeSet<String> = strings(&lt["permissions"]).into_iter().collect();
    let want: BTreeSet<String> = LOADTEST_PERMISSIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(got, want);
    for p in &got {
        for banned in ["fs:", "shell:", "opener:", "notification:"] {
            assert!(!p.starts_with(banned), "loadtest.json grants {p}");
        }
    }
    let default = capability("default.json");
    for w in strings(&default["windows"]) {
        assert!(
            w != "*" && !w.starts_with("loadtest"),
            "default.json matches {w}"
        );
    }
    let perms = permissions();
    for cmd in ["window_open_load_test", "monitor_show_run", "monitor_mute"] {
        assert!(
            perms.contains(&allow(cmd)),
            "default.json lacks {}",
            allow(cmd)
        );
    }
}

#[test]
fn ac07_e_idle_window_cannot_open_a_loadtest_window() {
    let data = tempfile::tempdir().unwrap();
    let (app, main) = build_mock_app(data.path());
    let want = err(
        &main,
        "run_plan",
        json!({ "target": { "kind": "workspace" } }),
    );
    let e = err(
        &main,
        "window_open_load_test",
        json!({ "open": open_arg(None, "load") }),
    );
    assert_eq!(code(&e), code(&want), "{e} vs {want}");
    assert!(loadtest_labels(&app).is_empty());
}

#[test]
fn ac16_d_show_run_opens_the_loadtest_window_of_the_monitors_root() {
    let fx = ops_fx();
    let health = fx.save_monitor(&fx.health());
    let (_other, w2) = other_main(&fx);
    let run = Id::new();
    let args = json!({ "monitorId": health["id"], "runId": run });
    let label = ok(&w2, "monitor_show_run", args.clone());
    let label = label.as_str().unwrap().to_owned();
    assert!(is_loadtest_label(&label), "{label}");
    let w = window_of(&fx.app, &label);
    let monitors = ok(&w, "monitor_list", json!({}));
    assert!(monitors.to_string().contains("Health check"), "{monitors}");
    let opens = on_window(&w, "loadtest://open");
    let again = ok(&w2, "monitor_show_run", args);
    assert_eq!(again, json!(label));
    assert_eq!(loadtest_labels(&fx.app), [label]);
    let got = settled(&opens);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["section"], "monitors");
    assert_eq!(got[0]["monitor_id"], health["id"]);
    assert_eq!(got[0]["run_id"], json!(run));
}

#[test]
fn ac08_e_request_menu_has_load_test() {
    let bar = labels("en");
    let request = bar
        .menus
        .iter()
        .find(|m| m.title == "Request")
        .expect("Request menu");
    let label = request.items.iter().find_map(|e| match e {
        MenuEntry::Command { id, label, .. } if id == "load-test" => Some(label.clone()),
        _ => None,
    });
    assert_eq!(label.as_deref(), Some("Load Test…"), "{:?}", request.items);
}
