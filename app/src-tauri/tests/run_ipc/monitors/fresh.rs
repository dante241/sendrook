//! Apps that start with `Health check` of `mon-api` in `settings.json` and the workspace
//! not open: alerts with no window at all, `monitor_show_run` creating the LoadTest
//! window, and `monitor_mute` from `main`.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Listener, Manager};

use super::fixture::Sink;
use super::fixture::*;
use crate::support::*;

/// Payloads of `event` sent to any target of `app`.
fn listen_all(app: &App<MockRuntime>, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    app.listen_any(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    sink
}

/// The app on `MockRuntime` without any window.
fn windowless(data: &Path) -> sendrook_app::ReleaseOnDrop<MockRuntime> {
    let options = sendrook_app::AppOptions {
        data_dir: data.to_path_buf(),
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
    assert!(app.webview_windows().is_empty());
    app
}

#[test]
fn ac15_b_no_window_means_no_card_but_the_os_notification() {
    let (srv, dir, data) = (
        server(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let m = mon_api(dir.path(), &srv.base).monitor();
    settings_with(data.path(), std::slice::from_ref(&m));
    let app = windowless(data.path());
    let notes = record_notes(&app);
    let cards = listen_all(&app, "monitor://failed");
    let next = next_on(&app, &m).expect("scheduled at start");
    assert_eq!(fire_on(&app, next + MIN), [id(&m)]);
    assert!(settled(&cards).is_empty());
    assert_eq!(notes.all().len(), 1, "{:?}", notes.all());
}

#[test]
fn ac16_d_show_run_creates_the_loadtest_window_of_the_monitors_root() {
    let (srv, dir, data) = (
        server(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let m = mon_api(dir.path(), &srv.base).monitor();
    settings_with(data.path(), std::slice::from_ref(&m));
    let (app, main) = build_mock_app(data.path());
    let ran = listen_all(&app, "monitor://ran");
    let next = next_on(&app, &m).expect("scheduled at start");
    assert_eq!(fire_on(&app, next + MIN), [id(&m)]);
    let run = settled(&ran)[0]["run"]["id"].clone();
    let is_lt = |l: &String| l.starts_with("loadtest-");
    assert!(!app.webview_windows().keys().any(is_lt));

    let opens = listen_all(&app, "loadtest://open");
    let args = json!({ "monitorId": m["id"], "runId": run });
    let label = ok(&main, "monitor_show_run", args);
    let label = label.as_str().unwrap().to_owned();
    assert!(label.starts_with("loadtest-"), "{label}");
    wait_until(|| app.get_webview_window(&label).is_some());
    let lt = app.get_webview_window(&label).unwrap();
    let list = ok(&lt, "monitor_list", json!({}));
    assert_eq!(
        list[0]["monitor"]["id"], m["id"],
        "bound to the monitor's root: {list}"
    );
    let got = settled(&opens);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["section"], "monitors");
    assert_eq!(got[0]["monitor_id"], m["id"]);
    assert_eq!(got[0]["run_id"], run);
}

#[test]
fn mute_from_main_with_no_workspace_open_mutes_the_monitor() {
    let (srv, dir, data) = (
        server(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let m = mon_api(dir.path(), &srv.base).monitor();
    settings_with(data.path(), std::slice::from_ref(&m));
    let (_app, main) = build_mock_app(data.path());
    ok(&main, "monitor_mute", json!({ "id": m["id"] }));
    let file = fs::read_to_string(data.path().join("settings.json")).unwrap();
    let settings: Value = serde_json::from_str(&file).unwrap();
    let until = settings["monitors"][0]["mute_until_ms"].as_u64();
    assert!(until.is_some_and(|u| u > now_ms()), "{settings}");
}
