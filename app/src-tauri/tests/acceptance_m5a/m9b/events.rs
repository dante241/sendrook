//! The mock events and the window lifecycle through IPC on `MockRuntime` with the real
//! engine: `mock://traffic` (`MockHit`) and `mock://changed` (`MockInfo`) reach the API
//! Design window of the engine and not `main` (listeners confirmed live by a probe; the
//! hit is matched with the engine's `mock_traffic`), and closing the last API Design
//! window of the engine stops its mocks.

use std::thread;
use std::time::Duration;

use serde_json::json;

use super::support::*;

/// How long `main` is watched for a `mock://traffic` it must not get.
const QUIET: Duration = Duration::from_millis(2500);

#[test]
fn ac25_a_a_request_to_the_mock_reaches_the_api_design_window_not_main() {
    let fx = fx();
    let (id, info) = fx.start_saved();
    let port = port_of(&info);
    let at_design = on_window(&fx.design, "mock://traffic");
    let at_main = on_window(fx.main(), "mock://traffic");

    assert_eq!(get(port, "/v1/users"), Some(200));

    let hit = at_design.wait("mock://traffic for GET /v1/users", |v| {
        v["mock"] == id.as_str() && v["method"] == "GET" && v["path"] == "/v1/users"
    });
    assert_eq!(hit["status"], 200, "{hit}");
    // The payload is the engine's `MockHit`: the same record `mock_traffic` holds.
    let logged = eventually("the hit in mock_traffic", || {
        let all = ok(&fx.design, "mock_traffic", json!({ "id": id }));
        all.as_array()
            .unwrap()
            .iter()
            .find(|h| h["seq"] == hit["seq"])
            .cloned()
    });
    assert_eq!(logged, hit, "mock://traffic payload = mock_traffic record");
    for key in [
        "mock",
        "seq",
        "at_ms",
        "method",
        "path",
        "status",
        "ms",
        "source",
        "operation",
    ] {
        assert!(hit.get(key).is_some(), "MockHit lacks {key}: {hit}");
    }

    thread::sleep(QUIET);
    assert!(
        at_main.all().is_empty(),
        "main got mock://traffic: {:?}",
        at_main.all()
    );
}

#[test]
fn ac25_b_mock_start_and_stop_send_mock_changed_to_the_api_design_window() {
    let fx = fx();
    let saved = fx.create_saved();
    let id = saved["id"].as_str().unwrap().to_owned();
    fx.set_saved_port(&id, 0);
    let changed = on_window(&fx.design, "mock://changed");

    let info = ok(&fx.design, "mock_start", json!({ "id": id }));
    let started = changed.wait("mock://changed running true", |v| {
        v["id"] == id.as_str() && v["running"] == true
    });
    assert_eq!(started["port"], info["port"], "{started}");
    assert_eq!(started["url"], info["url"], "{started}");

    assert_eq!(
        ok(&fx.design, "mock_stop", json!({ "id": id })),
        json!(true)
    );
    changed.wait("mock://changed running false", |v| {
        v["id"] == id.as_str() && v["running"] == false
    });
}

#[test]
fn ac25_c_closing_the_only_api_design_window_stops_the_engines_mocks() {
    let fx = fx();
    let (_, info) = fx.start_saved();
    let port = port_of(&info);
    assert_eq!(get(port, "/v1/users"), Some(200));

    ok(&fx.design, "window_close", json!({}));
    eventually("the API Design window to close", || {
        (!bound(&fx.design)).then_some(())
    });
    wait_refused(port);
    // `mock_*` commands are allowed only on API Design windows, so the engine's
    // `mock_list` is asked from a newly opened one (bound to the same engine).
    let design = fx.open_design();
    assert_eq!(ok(&design, "mock_list", json!({})), json!([]));
}

// M9B: one API Design window per engine (window reuse); AC-25.d reads as reopen keeps
// the mock.
#[test]
fn ac25_d_reopening_the_api_design_window_keeps_the_mock_answering() {
    let fx = fx();
    let (id, info) = fx.start_saved();
    let port = port_of(&info);

    let again = ok(
        fx.main(),
        "window_open_api_design",
        json!({ "open": { "spec": USERS } }),
    );
    assert_eq!(again, json!(fx.label), "the window is reused");
    assert!(bound(&fx.design), "the API Design window is still open");

    assert_eq!(get(port, "/v1/users"), Some(200), "the mock still answers");
    let list = fx.mock_list();
    assert!(
        list.iter()
            .any(|m| m["id"] == id.as_str() && m["running"] == true),
        "{list:?}"
    );
}
