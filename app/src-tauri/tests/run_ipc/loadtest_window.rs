//! `window_open_load_test` and the `loadtest-<ULID>` window lifecycle.

use std::thread;
use std::time::Duration;

use sendrook_app::windows::{WindowKind, WindowSpec};
use sendrook_model::{Id, LoadTestOpen, LoadTestSection, RunTarget};
use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

/// `^loadtest-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_loadtest_label(label: &str) -> bool {
    const ULID: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    label
        .strip_prefix("loadtest-")
        .is_some_and(|u| u.len() == 26 && u.chars().all(|c| ULID.contains(c)))
}

fn open_arg(target: Option<&Id>, section: &str) -> Value {
    let target = target.map(|id| json!({ "kind": "item", "id": id }));
    json!({ "target": target, "section": section, "monitor_id": null, "run_id": null })
}

fn open(from: &Window, arg: Value) -> String {
    let label = ok(from, "window_open_load_test", json!({ "open": arg }));
    label.as_str().unwrap().to_owned()
}

fn window(from: &Window, label: &str) -> Window {
    let app = from.app_handle().clone();
    wait_until(|| app.get_webview_window(label).is_some());
    app.get_webview_window(label).unwrap()
}

/// Whether window `w` is still bound to an engine (closed windows are not).
fn bound(w: &Window) -> bool {
    invoke(w, "env_list", json!({})).is_ok()
}

fn loadtest_count(w: &Window) -> usize {
    let all = w.app_handle().webview_windows();
    all.keys().filter(|l| l.starts_with("loadtest-")).count()
}

#[test]
fn ac07_a_load_test_spec_is_sized_and_encodes_its_query() {
    let (id, monitor, run) = (Id::new(), Id::new(), Id::new());
    let open = LoadTestOpen {
        target: Some(RunTarget::Item(id)),
        section: LoadTestSection::Monitors,
        monitor_id: Some(monitor),
        run_id: Some(run),
    };
    let spec = WindowSpec::load_test("loadtest-x", &open);
    assert_eq!(spec.label, "loadtest-x");
    let want = format!(
        "index.html?view=loadtest&section=monitors&target=item%3A{id}&monitor={monitor}&run={run}"
    );
    assert_eq!(spec.url, want);
    assert_eq!(
        (spec.size, spec.min_size),
        ((1280.0, 800.0), (900.0, 560.0))
    );
    assert_eq!(spec.kind, WindowKind::LoadTest);
    let runner = WindowSpec::runner("runner-x", RunTarget::Workspace);
    assert_eq!(spec.traffic_light, runner.traffic_light);

    let bare = LoadTestOpen {
        target: Some(RunTarget::Workspace),
        section: LoadTestSection::Load,
        monitor_id: None,
        run_id: None,
    };
    let url = WindowSpec::load_test("loadtest-y", &bare).url;
    assert_eq!(
        url,
        "index.html?view=loadtest&section=load&target=workspace"
    );
    let none = LoadTestOpen {
        target: None,
        ..bare
    };
    let url = WindowSpec::load_test("loadtest-y", &none).url;
    assert_eq!(url, "index.html?view=loadtest&section=load");
}

#[test]
fn ac07_a_open_returns_a_loadtest_window_bound_to_the_callers_engine() {
    let f = fx(true);
    let label = open(&f.h.main, open_arg(Some(&f.ws.status), "load"));
    assert!(is_loadtest_label(&label), "{label}");
    let lt = window(&f.h.main, &label);
    let url = lt.url().unwrap().to_string();
    let target = format!("target=item%3A{}", f.ws.status);
    for part in ["view=loadtest", "section=load", target.as_str()] {
        assert!(url.contains(part), "{url} lacks {part}");
    }
    let envs = ok(&lt, "env_list", json!({}));
    assert!(envs.to_string().contains("Staging"), "{envs}");
}

#[test]
fn ac07_b_reopen_from_the_same_engine_reuses_the_window_and_sends_open() {
    let f = fx(true);
    let label = open(&f.h.main, open_arg(None, "load"));
    let lt = window(&f.h.main, &label);
    let opens = record(&lt, "loadtest://open");
    let again = open_arg(Some(&f.ws.slow), "monitors");
    assert_eq!(open(&f.h.main, again.clone()), label);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(*opens.lock().unwrap(), [again]);
    assert_eq!(loadtest_count(&f.h.main), 1);

    let other = shop(&f.srv);
    let target = json!({ "type": "workspace", "path": other.root() });
    let made = ok(&f.h.main, "window_open", json!({ "target": target }));
    let w2 = window(&f.h.main, made["label"].as_str().unwrap());
    let second = open(&w2, open_arg(None, "load"));
    assert!(is_loadtest_label(&second) && second != label, "{second}");
}

#[test]
fn ac07_c_loadtest_is_not_main_and_closes_with_the_last_main_window() {
    let f = fx(true);
    let label = open(&f.h.main, open_arg(Some(&f.ws.slow), "load"));
    assert!(!label.starts_with("workspace-") && !label.starts_with("runner-"));
    let lt = window(&f.h.main, &label);
    // `window_has_main` reads the open window labels; MockRuntime keeps closed windows
    // registered, so its answer once main closed is not observable here.
    ok(
        &f.h.main,
        "window_open_settings",
        json!({ "section": null }),
    );
    let settings = window(&f.h.main, "settings");
    assert_eq!(
        ok(&settings, "window_has_main", json!({})),
        true,
        "main is open"
    );
    let spec = json!({ "vus": "1", "rps": "", "duration": "30s", "ramp_up": "0", "environment": "Staging" });
    let target = json!({ "kind": "item", "id": f.ws.slow });
    let id = run_id();
    let events = record(&lt, &format!("load://{id}"));
    ok(
        &lt,
        "load_start",
        json!({ "runId": id, "target": target, "spec": spec }),
    );
    wait_until(|| f.srv.paths().iter().any(|p| p == "/slow"));
    ok(&f.h.main, "window_close", json!({}));
    // MockRuntime never reports a destroyed window (no event, label kept registered);
    // a closed window is one the app released: its commands no longer find a binding.
    wait_until(|| !bound(&lt));
    let all = finished(&events);
    let end = &all.last().unwrap()["Completed"];
    assert_eq!(end["cancelled"], true, "the load ended cancelled: {all:?}");
    thread::sleep(Duration::from_millis(1500));
    let sent = f.srv.paths().len();
    thread::sleep(Duration::from_millis(2000));
    assert_eq!(
        f.srv.paths().len(),
        sent,
        "the load stopped with its window"
    );
}

#[test]
fn ac07_c_closing_the_loadtest_window_cancels_its_load_and_drops_its_slot() {
    let f = fx(true);
    let lt = window(
        &f.h.main,
        &open(&f.h.main, open_arg(Some(&f.ws.slow), "load")),
    );
    let spec = json!({ "vus": "1", "rps": "", "duration": "30s", "ramp_up": "0", "environment": "Staging" });
    let target = json!({ "kind": "item", "id": f.ws.slow });
    ok(
        &lt,
        "load_start",
        json!({ "runId": run_id(), "target": target, "spec": spec }),
    );
    wait_until(|| f.srv.paths().iter().any(|p| p == "/slow"));
    ok(&lt, "window_close", json!({}));
    thread::sleep(Duration::from_millis(1500));
    let sent = f.srv.paths().len();
    thread::sleep(Duration::from_millis(2000));
    assert_eq!(
        f.srv.paths().len(),
        sent,
        "no request after the window closed"
    );

    let again = window(&f.h.main, &open(&f.h.main, open_arg(None, "load")));
    assert_ne!(again.label(), lt.label(), "a new window");
    let e = err(
        &again,
        "load_export",
        json!({ "kind": "json", "path": null }),
    );
    assert_eq!(e["code"], "load.no_report", "{e}");
}

#[test]
fn ac07_c_window_has_main_does_not_count_a_loadtest_window() {
    // MockRuntime keeps closed windows registered, so the app starts with no main window
    // instead: only Settings and a LoadTest window.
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
    let open: LoadTestOpen = serde_json::from_value(open_arg(None, "load")).unwrap();
    let label = format!("loadtest-{}", Id::new());
    let spec = WindowSpec::load_test(&label, &open);
    sendrook_app::windows::build_window(app.handle(), spec).unwrap();
    assert!(app.get_webview_window(&label).is_some());
    assert_eq!(ok(&settings, "window_has_main", json!({})), false);
}

#[test]
fn ac07_e_an_idle_window_gets_the_no_workspace_error_and_no_window() {
    let h = harness();
    let want = err(
        &h.main,
        "run_plan",
        json!({ "target": { "kind": "workspace" } }),
    );
    let e = err(
        &h.main,
        "window_open_load_test",
        json!({ "open": open_arg(None, "load") }),
    );
    assert_eq!(e["code"], want["code"], "{e} vs {want}");
    assert_eq!(loadtest_count(&h.main), 0);
}
