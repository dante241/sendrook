//! AC-03.e: selecting an environment or writing config emits `workspace://changed`
//! carrying `active_env` + `vars_revision` to every window bound to that
//! workspace, and to no window of another workspace.

use std::time::Duration;

use serde_json::{Value, json};

use crate::m3::{Events, add_env, harness, on_window, revision, var, workspace};

const WAIT: Duration = Duration::from_secs(10);

fn expect(ev: &Events, label: &str, pred: impl Fn(&Value) -> bool) {
    assert!(
        ev.wait_match(WAIT, pred).is_some(),
        "{label} got no matching workspace://changed: {:?}",
        ev.all()
    );
}

#[test]
fn ac03_e_env_select_and_item_config_set_reach_only_windows_of_that_workspace() {
    let h = harness();
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let b = workspace(&h.main, "http://127.0.0.1:9/");
    h.ok("workspace_open", json!({ "path": a.dir.path() }));
    let on_b = h.open_workspace_window(&h.main, b.dir.path());
    let also_a = h.open_request_window(&h.main, &a.request);
    let dev = add_env(&h.main, "Dev", json!([var("who", "dev")]));
    std::thread::sleep(Duration::from_millis(500));

    let main_ev = on_window(&h.main, "workspace://changed");
    let a_ev = on_window(&also_a, "workspace://changed");
    let b_ev = on_window(&on_b, "workspace://changed");

    let r = revision(&h.main);
    h.ok("env_select", json!({ "id": dev }));
    let selected = |v: &Value| v["active_env"] == dev && v["vars_revision"].as_u64() == Some(r);
    expect(&main_ev, "main", selected);
    expect(&a_ev, "second window of A", selected);

    let cfg = h.ok(
        "item_config_set",
        json!({
            "id": a.collection,
            "variables": [var("c", "1")],
            "headers": [],
            "auth": { "type": "inherit" },
            "expectedRevision": r,
        }),
    );
    let next = cfg["revision"].as_u64().unwrap();
    assert_eq!(next, r + 1);
    let written = |v: &Value| v["vars_revision"].as_u64() == Some(next) && v["active_env"] == dev;
    expect(&main_ev, "main", written);
    expect(&a_ev, "second window of A", written);

    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        b_ev.len(),
        0,
        "workspace B's window received {:?}",
        b_ev.all()
    );
}

#[test]
fn ac03_e_env_select_from_second_window_reaches_the_first() {
    let h = harness();
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let dev = add_env(&h.main, "Dev", json!([]));
    let also_a = h.open_request_window(&h.main, &a.request);
    std::thread::sleep(Duration::from_millis(300));
    let main_ev = on_window(&h.main, "workspace://changed");
    crate::m3::ok(&also_a, "env_select", json!({ "id": dev }));
    expect(&main_ev, "main", |v| v["active_env"] == dev);
    crate::m3::ok(&also_a, "env_select", json!({ "id": null }));
    expect(&main_ev, "main", |v| v["active_env"].is_null());
}
