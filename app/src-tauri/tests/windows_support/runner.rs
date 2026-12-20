//! The Runner window: `window_open_runner` (one `runner-<ULID>` window per engine,
//! bound to the caller's engine), `window_reveal_request` (`request://open` to a main
//! window of the same engine) and the Runner closing with the last main window of its
//! engine (D49). MockRuntime never unregisters a destroyed window, so a closed window
//! is one whose commands no longer find its binding.

use super::*;

/// `^runner-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_runner_label(label: &str) -> bool {
    label.strip_prefix("runner-").is_some_and(is_ulid)
}

fn item(id: &str) -> Value {
    json!({ "kind": "item", "id": id })
}

/// Opens the Runner from `from` on `target`; returns its label.
fn open_runner(from: &Window, target: Value) -> String {
    let label = ok(from, "window_open_runner", json!({ "target": target }));
    label.as_str().unwrap().to_owned()
}

/// Whether window `w` is still bound to an engine (`env_list` is granted to every window).
fn bound(w: &Window) -> bool {
    invoke(w, "env_list", json!({})).is_ok()
}

fn not_allowed(e: &Value) -> bool {
    e.as_str().is_some_and(|s| s.contains("not allowed"))
}

#[test]
fn ac16_a_the_runner_spec_is_sized_and_shaped_like_a_workspace_window() {
    use sendrook_app::windows::{WindowKind, WindowSpec};
    use sendrook_model::{Id, RunTarget};
    let id = Id::new();
    let spec = WindowSpec::runner("runner-x", RunTarget::Item(id));
    assert_eq!(spec.label, "runner-x");
    assert!(
        spec.url.starts_with("index.html?view=runner&target="),
        "{}",
        spec.url
    );
    assert!(spec.url.ends_with(&id.to_string()), "{}", spec.url);
    assert_eq!(spec.size, (1100.0, 720.0));
    assert_eq!(spec.min_size, (820.0, 520.0));
    assert_eq!(spec.kind, WindowKind::Runner);
    assert_eq!(spec.traffic_light, WindowSpec::main("x").traffic_light);
}

#[test]
fn ac16_a_window_open_runner_binds_a_runner_window_to_the_callers_engine() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let label = open_runner(&h.main, item(&ws.request));
    assert!(is_runner_label(&label), "{label}");
    let runner = h.window(&label);
    let url = runner.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    let query = query_of(&runner);
    assert_eq!(query[0], ("view".to_owned(), "runner".to_owned()), "{url}");
    assert!(
        query
            .iter()
            .any(|(k, v)| k == "target" && v.ends_with(&ws.request)),
        "{url}"
    );

    assert_eq!(
        ok(&runner, "env_list", json!({})),
        h.ok("env_list", json!({}))
    );
    set_url(&h.main, &ws.request, "http://draft.example/");
    assert_eq!(
        ok(&runner, "workspace_dirty", json!({})),
        json!([ws.request])
    );
}

#[test]
fn ac16_b_a_second_open_on_the_same_engine_retargets_the_open_runner() {
    let t = two_windows();
    let label = open_runner(&t.h.main, json!({ "kind": "workspace" }));
    let runner = t.h.window(&label);
    let retarget = on_window(&runner, "runner://target");
    let before = t.h.app.webview_windows().len();

    assert_eq!(open_runner(&t.w2, item(&t.ws.request)), label);
    assert_eq!(t.h.app.webview_windows().len(), before, "no second runner");
    assert_eq!(
        retarget.wait(1, Duration::from_secs(5)),
        vec![item(&t.ws.request)]
    );
}

#[test]
fn ac16_b_each_engine_gets_its_own_runner() {
    let h = harness();
    let v = workspace(&h.main, "http://127.0.0.1:9/");
    let w = workspace(&h.main, "http://127.0.0.1:9/");
    let wv = h.open_workspace_window(&h.main, v.dir.path());
    let of_w = open_runner(&h.main, item(&w.request));
    let of_v = open_runner(&wv, item(&v.request));
    assert!(is_runner_label(&of_v), "{of_v}");
    assert_ne!(of_w, of_v);
    assert_eq!(tree_root(&h.main), w.root());
    let runner_v = h.window(&of_v);
    assert_eq!(
        ok(&runner_v, "env_list", json!({})),
        ok(&wv, "env_list", json!({}))
    );
}

#[test]
fn ac16_c_a_runner_window_is_not_a_main_window() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let label = open_runner(&h.main, item(&ws.request));
    assert!(!label.starts_with("workspace-"), "{label}");

    // The mock runtime never unregisters a destroyed window: the app without a main
    // window is one where only the settings window and a runner window were created.
    let data = tempfile::tempdir().unwrap();
    let app = build(mock_builder(), data.path());
    let settings = tauri::WebviewWindowBuilder::new(&*app, "settings", Default::default())
        .build()
        .unwrap();
    tauri::WebviewWindowBuilder::new(&*app, label, Default::default())
        .build()
        .unwrap();
    assert_eq!(ok(&settings, "window_has_main", json!({})), json!(false));
}

#[test]
fn ac16_e_a_runner_may_plan_a_run_but_not_send_a_request() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let runner = h.window(&open_runner(&h.main, item(&ws.request)));
    if let Err(e) = invoke(&runner, "run_plan", json!({ "target": item(&ws.request) })) {
        assert!(!not_allowed(&e), "run_plan: {e}");
    }
    let args =
        json!({ "tabId": new_id(), "id": ws.request, "promptAnswers": {}, "remember": false });
    assert!(not_allowed(&err(&runner, "request_send", args)));
}

#[test]
fn ac16_h_window_close_of_the_engines_last_main_window_closes_its_runner() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let runner = h.window(&open_runner(&h.main, item(&ws.request)));
    assert!(bound(&runner));
    ok(&h.main, "window_close", json!({}));
    let closed = wait_for(Duration::from_secs(5), || (!bound(&runner)).then_some(()));
    assert!(
        closed.is_some(),
        "the runner is released with the last main window"
    );
    assert!(!bound(&h.main));
}

#[test]
fn ac16_h_a_close_request_of_the_engines_last_main_window_closes_its_runner() {
    let t = two_windows();
    let runner = t.h.window(&open_runner(&t.w2, item(&t.ws.request)));
    let _elsewhere = workspace(&t.h.main, "http://127.0.0.1:9/");
    request_close(&t.h, &t.w2);
    let closed = wait_for(Duration::from_secs(5), || (!bound(&runner)).then_some(()));
    assert!(
        closed.is_some(),
        "the runner is released with the last main window"
    );
    assert!(released(&t.w2));
}

#[test]
fn ac16_h_the_runner_stays_while_another_main_window_shows_its_engine() {
    let t = two_windows();
    let runner = t.h.window(&open_runner(&t.h.main, item(&t.ws.request)));
    ok(&t.h.main, "window_close", json!({}));
    std::thread::sleep(Duration::from_millis(300));
    assert!(bound(&runner), "the runner keeps working");
    assert_eq!(
        ok(&runner, "env_list", json!({})),
        ok(&t.w2, "env_list", json!({}))
    );
}

#[test]
fn ac24_b_reveal_request_sends_request_open_to_a_main_window_of_the_engine() {
    let h = harness();
    let v = workspace(&h.main, "http://127.0.0.1:9/");
    let w = workspace(&h.main, "http://127.0.0.1:9/");
    let wv = h.open_workspace_window(&h.main, v.dir.path());
    let runner = h.window(&open_runner(&h.main, item(&w.request)));
    let shown = on_window(&h.main, "request://open");
    let elsewhere = on_window(&wv, "request://open");

    let args = json!({ "requestId": w.request });
    assert_eq!(ok(&runner, "window_reveal_request", args), json!(true));
    assert_eq!(
        shown.wait(1, Duration::from_secs(5)),
        vec![json!({ "request_id": w.request })]
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        elsewhere.all().is_empty(),
        "only a window of the runner's engine"
    );
}

#[test]
fn ac24_c_without_a_main_window_of_the_engine_reveal_returns_false() {
    let h = harness();
    let v = workspace(&h.main, "http://127.0.0.1:9/");
    let w = workspace(&h.main, "http://127.0.0.1:9/");
    let runner = h.window(&open_runner(&h.main, item(&w.request)));
    let asked = on_window(&h.main, "request://open");
    h.ok("workspace_open", json!({ "path": v.dir.path() }));

    let args = json!({ "requestId": w.request });
    assert_eq!(ok(&runner, "window_reveal_request", args), json!(false));
    std::thread::sleep(Duration::from_millis(100));
    assert!(asked.all().is_empty(), "{:?}", asked.all());

    let target = json!({ "type": "request", "request_id": w.request });
    let opened = open_window(h.app.handle(), &runner, target);
    assert!(is_window_label(opened.label()), "{}", opened.label());
    assert_eq!(tree_root(&opened), w.root());
}
