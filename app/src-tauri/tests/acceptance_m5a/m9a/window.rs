//! `window_open_api_design` through IPC: one `apidesign-<ULID>` window per engine on
//! `index.html?view=apidesign&spec=…`, reused with `apidesign://open` on a second call,
//! refused without a workspace, and asked (`window://close-requested`) then closed when
//! the last main window of its engine closes. MockRuntime has no window geometry, so the
//! size is read from the window spec the command builds.

use sendrook_app::windows::WindowSpec;
use sendrook_model::ApiDesignOpen;
use serde_json::{Value, json};
use tauri::Manager;

use super::support::*;

#[test]
fn ac23_a_window_open_api_design_opens_an_apidesign_window_on_the_spec() {
    let fx = fx();
    let (label, w) = fx.api_design(json!(PETS));
    assert!(is_api_design_label(&label), "{label}");
    let url = w.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(
        url.query(),
        Some("view=apidesign&spec=specs%2Fpets.yaml"),
        "{url}"
    );

    let spec = WindowSpec::api_design(
        &label,
        &ApiDesignOpen {
            spec: Some(PETS.into()),
        },
    );
    assert_eq!(spec.url, "index.html?view=apidesign&spec=specs%2Fpets.yaml");
    assert_eq!(spec.size, (1280.0, 800.0));
    assert_eq!(spec.min_size, (900.0, 560.0));
    assert_eq!(
        ok(&w, "spec_list", json!({}))[0]["path"],
        PETS,
        "bound to the caller's engine"
    );
}

#[test]
fn ac23_b_a_second_call_reuses_the_window_and_sends_apidesign_open() {
    let fx = fx();
    let (label, w) = fx.api_design(Value::Null);
    let opened = on_window(&w, "apidesign://open");
    let before = fx.h.app.webview_windows().len();

    let again = ok(
        fx.main(),
        "window_open_api_design",
        json!({ "open": { "spec": PETS } }),
    );
    assert_eq!(again, json!(label));
    assert_eq!(fx.h.app.webview_windows().len(), before, "no new window");
    assert_eq!(fx.api_design_labels(), vec![label]);
    opened.wait("apidesign://open", |v| *v == json!({ "spec": PETS }));
}

#[test]
fn ac23_c_an_engine_without_a_workspace_is_refused() {
    let h = app();
    let e = err(
        &h.main,
        "window_open_api_design",
        json!({ "open": { "spec": PETS } }),
    );
    assert_eq!(e["code"], "engine.no_workspace", "{e}");
    let all = h.app.webview_windows();
    assert!(
        all.keys().all(|l| !l.starts_with("apidesign-")),
        "{:?}",
        all.keys()
    );
}

#[test]
fn ac23_d_closing_the_last_main_window_asks_api_design_then_closes_it() {
    let fx = fx();
    let (_, w) = fx.api_design(json!(PETS));
    let asked = on_window(&w, "window://close-requested");

    ok(fx.main(), "window_close", json!({}));
    asked.wait("window://close-requested", |v| *v == json!([]));
    // Its answer may come after the 2 s limit already closed it.
    let _ = invoke(&w, "window_close", json!({}));
    eventually("the API Design window to close", || {
        (!bound(&w)).then_some(())
    });
}

#[test]
fn ac23_d_an_unanswered_api_design_window_closes_after_the_limit() {
    let fx = fx();
    let (_, w) = fx.api_design(json!(PETS));
    let asked = on_window(&w, "window://close-requested");

    ok(fx.main(), "window_close", json!({}));
    asked.wait("window://close-requested", |v| *v == json!([]));
    eventually("the API Design window to close by itself", || {
        (!bound(&w)).then_some(())
    });
}
