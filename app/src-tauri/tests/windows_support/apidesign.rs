//! The API Design window: `window_open_api_design` (one `apidesign-<ULID>` window per
//! engine, bound to the caller's engine), its spec, and its close handshake: a close
//! request (its own, or the last main window of its engine closing) reaches the window
//! as `window://close-requested` and it closes only after its `window_close` (or the
//! 2 s limit when the main window went). MockRuntime never unregisters a destroyed
//! window, so a closed window is one whose commands no longer find its binding.
//! The Window menu item `api-design` (AC-23.e) is checked here too. Not here: the
//! palette command and its cheat sheet row (AC-23.f) and the `?view=apidesign` render
//! (AC-23.g) are UI behaviour, proven by the UI tests (`commands.test.ts`,
//! `apidesign-shell.test.ts`); the native macOS shortcuts (AC-23.h) are `[manual]`.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Emitter, EventTarget};

use super::*;

/// `^apidesign-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_api_design_label(label: &str) -> bool {
    label.strip_prefix("apidesign-").is_some_and(is_ulid)
}

/// Opens the API Design window from `from` on `spec`; returns its label.
fn open_api_design(from: &Window, spec: Value) -> String {
    let label = ok(
        from,
        "window_open_api_design",
        json!({ "open": { "spec": spec } }),
    );
    label.as_str().unwrap().to_owned()
}

/// Whether window `w` is still bound to an engine (`env_list` is granted to it).
fn bound(w: &Window) -> bool {
    invoke(w, "env_list", json!({})).is_ok()
}

fn api_design_count(h: &Harness) -> usize {
    let all = h.app.webview_windows();
    all.keys().filter(|l| l.starts_with("apidesign-")).count()
}

/// Events of `event` delivered to `w`, from a listener confirmed live by a probe
/// (probes are not recorded).
fn live(w: &Window, event: &str) -> Events {
    const PROBE: &str = "apidesign-test://probe";
    let target = EventTarget::webview_window(w.label());
    loop {
        let ev = Events::default();
        let armed = Arc::new(AtomicBool::new(false));
        let (store, hit) = (Arc::clone(&ev.0), Arc::clone(&armed));
        let id = w.listen(event.to_owned(), move |e| {
            let v: Value = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
            if v == PROBE {
                hit.store(true, Ordering::SeqCst);
            } else {
                store.lock().unwrap().push(v);
            }
        });
        for _ in 0..10 {
            w.emit_to(target.clone(), event, PROBE).unwrap();
            if armed.load(Ordering::SeqCst) {
                return ev;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        w.unlisten(id);
    }
}

/// Runs the app's answer to a close request of `w` (what `CloseRequested` does inside
/// `App::run`).
fn ask_close(h: &Harness, w: &Window) {
    tauri::async_runtime::block_on(sendrook_app::windows::close_requested(
        h.app.handle().clone(),
        w.label().to_owned(),
    ));
}

#[test]
fn ac23_e_the_window_menu_lists_api_design_right_after_open_window() {
    use sendrook_app::menu::MenuEntry;
    let menus = sendrook_app::menu::labels("en").menus;
    let ids_of = |items: &[MenuEntry]| -> Vec<(String, String)> {
        items
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Command { id, label, .. } => Some((id.clone(), label.clone())),
                _ => None,
            })
            .collect()
    };
    let window = menus
        .iter()
        .map(|m| ids_of(&m.items))
        .find(|ids| ids.iter().any(|(id, _)| id == "open-window"))
        .expect("a menu holds open-window");
    let at = window
        .iter()
        .position(|(id, _)| id == "open-window")
        .unwrap();
    let menu_ftl = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales/en/menu.ftl"),
    )
    .unwrap();
    let label = menu_ftl
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "menu-window-api-design")
        .map(|(_, v)| v.trim().to_owned())
        .expect("en/menu.ftl has menu-window-api-design");
    assert_eq!(
        window.get(at + 1),
        Some(&("api-design".to_owned(), label)),
        "{window:?}"
    );
    let elsewhere = menus
        .iter()
        .flat_map(|m| ids_of(&m.items))
        .filter(|(id, _)| id == "api-design")
        .count();
    assert_eq!(elsewhere, 1, "api-design appears once in the menu bar");
}

#[test]
fn ac23_a_the_api_design_spec_is_sized_and_encodes_its_spec() {
    use sendrook_app::windows::{WindowKind, WindowSpec};
    use sendrook_model::ApiDesignOpen;
    let open = ApiDesignOpen {
        spec: Some("specs/pets.yaml".into()),
    };
    let spec = WindowSpec::api_design("apidesign-x", &open);
    assert_eq!(spec.label, "apidesign-x");
    assert_eq!(spec.url, "index.html?view=apidesign&spec=specs%2Fpets.yaml");
    assert_eq!(spec.size, (1280.0, 800.0));
    assert_eq!(spec.min_size, (900.0, 560.0));
    assert_eq!(spec.kind, WindowKind::ApiDesign);
    let bare = WindowSpec::api_design("apidesign-y", &ApiDesignOpen { spec: None });
    assert_eq!(bare.url, "index.html?view=apidesign");
}

#[test]
fn ac23_a_window_open_api_design_binds_an_apidesign_window_to_the_callers_engine() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let label = open_api_design(&h.main, json!("specs/pets.yaml"));
    assert!(is_api_design_label(&label), "{label}");
    let window = h.window(&label);
    let url = window.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(
        url.query(),
        Some("view=apidesign&spec=specs%2Fpets.yaml"),
        "{url}"
    );
    assert_eq!(
        query_of(&window),
        pairs(&[("view", "apidesign"), ("spec", "specs/pets.yaml")])
    );
    assert_eq!(
        ok(&window, "env_list", json!({})),
        h.ok("env_list", json!({}))
    );
}

#[test]
fn ac23_b_a_second_open_reuses_the_window_and_sends_apidesign_open() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let label = open_api_design(&h.main, Value::Null);
    let window = h.window(&label);
    let opened = live(&window, "apidesign://open");
    let before = h.app.webview_windows().len();

    assert_eq!(open_api_design(&h.main, json!("specs/pets.yaml")), label);
    assert_eq!(h.app.webview_windows().len(), before, "no second window");
    assert_eq!(api_design_count(&h), 1);
    assert_eq!(
        opened.wait(1, Duration::from_secs(5)),
        vec![json!({ "spec": "specs/pets.yaml" })]
    );
}

#[test]
fn ac23_c_an_engine_without_a_workspace_gets_no_workspace_and_no_window() {
    let h = harness();
    let e = err(
        &h.main,
        "window_open_api_design",
        json!({ "open": { "spec": null } }),
    );
    assert_eq!(e["code"], "engine.no_workspace", "{e}");
    assert_eq!(api_design_count(&h), 0);
}

#[test]
fn ac23_d_closing_the_last_main_window_asks_the_api_design_window_before_closing_it() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let window = h.window(&open_api_design(&h.main, Value::Null));
    let asked = live(&window, "window://close-requested");

    ok(&h.main, "window_close", json!({}));
    assert_eq!(asked.wait(1, Duration::from_secs(5)), vec![json!([])]);
    // Its answer may come after the 2 s limit already closed it.
    let _ = invoke(&window, "window_close", json!({}));
    assert!(!bound(&window), "closed after its window_close");
}

#[test]
fn ac23_d_an_unanswered_api_design_window_closes_after_the_limit_with_the_last_main() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let window = h.window(&open_api_design(&h.main, Value::Null));
    let asked = live(&window, "window://close-requested");

    ask_close(&h, &h.main);
    assert_eq!(asked.wait(1, Duration::from_secs(5)), vec![json!([])]);
    let closed = wait_for(Duration::from_secs(5), || (!bound(&window)).then_some(()));
    assert!(closed.is_some(), "closed within the 2 s limit");
}

#[test]
fn ac23_i_a_close_request_of_an_api_design_window_asks_it_and_waits_for_window_close() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let window = h.window(&open_api_design(&h.main, Value::Null));
    let asked = live(&window, "window://close-requested");
    let elsewhere = live(&h.main, "window://close-requested");

    ask_close(&h, &window);
    assert_eq!(asked.wait(1, Duration::from_secs(5)), vec![json!([])]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(bound(&window), "the window stays open until window_close");
    assert!(elsewhere.all().is_empty(), "only that window is asked");
    ok(&window, "window_close", json!({}));
    assert!(!bound(&window), "closed after its window_close");
    assert!(bound(&h.main), "main stays");
}
