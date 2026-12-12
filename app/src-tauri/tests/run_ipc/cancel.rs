//! Stopping a run: `run_cancel` while running / idle, and closing the Runner window.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::support::*;

/// Starts `[Slow, Get json]` on `w` and waits until the server received `/slow`.
fn start_slow(f: &Fx, w: &Window) -> std::sync::Arc<std::sync::Mutex<Vec<Value>>> {
    let id = run_id();
    let events = record(w, &format!("run://{id}"));
    let opts = options(&[&f.ws.slow, &f.ws.get_json], 1);
    ok(w, "run_start", start_args(&id, &f.ws.shop, opts));
    wait_until(|| f.srv.paths().iter().any(|p| p == "/slow"));
    events
}

#[test]
fn ac22_a_run_cancel_stops_the_run_and_completed_says_cancelled() {
    let f = fx(true);
    let events = start_slow(&f, &f.runner);
    assert_eq!(ok(&f.runner, "run_cancel", json!({})), true);

    let all = finished(&events);
    let last = all.last().unwrap();
    assert_eq!(last["Completed"]["cancelled"], true, "{last}");
    assert_eq!(f.srv.paths(), ["/slow"], "nothing is sent after the cancel");
}

#[test]
fn ac22_d_run_cancel_without_a_running_run_is_false() {
    let f = fx(true);
    assert_eq!(ok(&f.runner, "run_cancel", json!({})), false);

    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let opts = options(&[&f.ws.get_json], 1);
    ok(&f.runner, "run_start", start_args(&id, &f.ws.shop, opts));
    finished(&events);
    assert_eq!(
        ok(&f.runner, "run_cancel", json!({})),
        false,
        "after it ended"
    );
}

#[test]
fn ac22_d_closing_the_runner_cancels_its_run_and_drops_its_slot() {
    let f = fx(true);
    start_slow(&f, &f.runner);
    ok(&f.runner, "window_close", json!({}));
    thread::sleep(Duration::from_millis(2000));
    assert_eq!(
        f.srv.paths(),
        ["/slow"],
        "no request after the window closed"
    );

    let again = open_runner(&f.h.main, &f.ws.shop);
    assert_ne!(again.label(), f.runner.label());
    let args = json!({ "kind": "junit", "path": null });
    assert_eq!(err(&again, "run_export", args)["code"], "run.no_report");
}
