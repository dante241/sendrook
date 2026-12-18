//! `load_start` → `LoadProgress` on `load://<run_id>` of the calling window, the run slot
//! (`load.busy`, `load_cancel`) and the recorded load run.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fixture::Sink;
use super::fixture::*;
use crate::support::*;

fn kind(v: &Value) -> Option<&str> {
    v.get("Event")?["event"]["kind"].as_str()
}

#[test]
fn ac09_a_start_streams_started_ticks_then_completed_to_the_caller_only() {
    let fx = load_fx();
    let id = run_id();
    let mine = record(&fx.lt, &format!("load://{id}"));
    let main = record(&fx.h.main, &format!("load://{id}"));
    let got = start(&fx.lt, &id, fx.health, spec("2", "4", "2s", "0"));
    assert_eq!(got, Ok(Value::Null));
    let all = ended(&mine);
    assert_eq!(kind(&all[0]), Some("started"), "{all:?}");
    let (last, rest) = all.split_last().unwrap();
    assert!(rest.iter().all(|e| e.get("Event").is_some()), "{all:?}");
    assert!(rest.iter().filter(|e| kind(e) == Some("tick")).count() >= 2);
    let requests = last["Completed"]["totals"]["requests"].as_u64().unwrap();
    assert!((6..=10).contains(&requests), "{requests}");
    assert!(main.lock().unwrap().is_empty(), "only the calling window");
}

#[test]
fn ac09_b_every_event_has_the_configured_time_span_and_a_growing_scale() {
    let fx = load_fx();
    let all = run_short(&fx);
    let span = sendrook_engine::chart::axis(0.0, 2000).x_ticks;
    let (mut y_max, mut p99_us) = (0.0, 0u64);
    for e in all.iter().filter_map(|e| e.get("Event")) {
        let axis = &e["axis"];
        assert_eq!(
            axis["x_ticks"],
            json!(span),
            "span = configured duration: {axis}"
        );
        if e["event"]["kind"] == "tick" {
            p99_us = p99_us.max(e["event"]["p99_us"].as_u64().unwrap());
            let y = axis["y_max"].as_f64().unwrap();
            assert!(y >= y_max, "y_max fell: {y} < {y_max}");
            assert!(y >= (p99_us / 1000) as f64, "{y} ms < p99 {p99_us} us");
            y_max = y;
        }
    }
}

#[test]
fn ac09_c_preflight_errors_return_at_once_without_events_and_free_the_slot() {
    let fx = load_fx();
    let cases = [
        (fx.health, spec("x", "", "2s", "0"), "load.invalid"),
        (fx.health, spec("2", "", "11m", "0"), "load.cap_exceeded"),
        (
            fx.health,
            spec_on("2", "", "2s", "0", Some("Nope")),
            "env.not_found",
        ),
        (
            fx.prompted,
            spec("1", "", "1s", "0"),
            "template.prompt_required",
        ),
    ];
    for (target, s, want) in cases {
        let id = run_id();
        let events = record(&fx.lt, &format!("load://{id}"));
        let e = start(&fx.lt, &id, target, s).unwrap_err();
        assert_eq!(code(&e), want, "{e}");
        assert!(settled(&events).is_empty(), "{want}: no event");
    }
    assert_eq!(fx.srv.count(), 0, "nothing sent");
    let all = run_short(&fx);
    assert!(all.last().unwrap().get("Completed").is_some(), "{all:?}");
}

#[test]
fn ac09_d_a_second_start_while_running_is_busy_and_the_first_finishes() {
    let fx = load_fx();
    let id = run_id();
    let first = record(&fx.lt, &format!("load://{id}"));
    start(&fx.lt, &id, fx.health, spec("2", "4", "2s", "0")).unwrap();
    let other = run_id();
    let second = record(&fx.lt, &format!("load://{other}"));
    let e = start(&fx.lt, &other, fx.health, spec("1", "", "1s", "0")).unwrap_err();
    assert_eq!(code(&e), "load.busy", "{e}");
    let all = ended(&first);
    assert!(all.last().unwrap().get("Completed").is_some(), "{all:?}");
    assert!(second.lock().unwrap().is_empty());
}

/// Starts `Slow` for 30 s and waits until `/slow` arrived; the event sink.
fn start_slow(fx: &LoadFx) -> Sink {
    let id = run_id();
    let events = record(&fx.lt, &format!("load://{id}"));
    start(&fx.lt, &id, fx.slow, spec("1", "", "30s", "0")).unwrap();
    fx.srv.wait_path("/slow");
    events
}

#[test]
fn ac09_e_cancel_stops_a_waiting_load_within_a_second() {
    let fx = load_fx();
    assert_eq!(ok(&fx.lt, "load_cancel", json!({})), false, "idle");
    let events = start_slow(&fx);
    let at = Instant::now();
    assert_eq!(ok(&fx.lt, "load_cancel", json!({})), true);
    wait_until(|| {
        events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.get("Completed").is_some())
    });
    assert!(at.elapsed() <= Duration::from_secs(1), "{:?}", at.elapsed());
    let all = ended(&events);
    assert_eq!(report_of(&all)["cancelled"], true);
    assert_eq!(ok(&fx.lt, "load_cancel", json!({})), false, "after the end");
}

fn load_runs(fx: &LoadFx) -> Vec<Value> {
    let query = json!({ "query": { "monitor_id": null, "kind": "load", "limit": 0 } });
    let runs = ok(&fx.lt, "run_history_list", query);
    runs.as_array().unwrap().clone()
}

#[test]
fn ac09_f_finished_and_cancelled_loads_are_recorded_as_load_runs() {
    let fx = load_fx();
    let done = report_of(&run_short(&fx));
    let events = start_slow(&fx);
    ok(&fx.lt, "load_cancel", json!({}));
    let cancelled = report_of(&ended(&events));
    wait_until(|| load_runs(&fx).len() == 2);
    for (run, report) in load_runs(&fx).iter().zip([cancelled, done]) {
        assert_eq!(
            (&run["source"], &run["kind"]),
            (&json!("load"), &json!("load"))
        );
        let record = ok(&fx.lt, "run_history_get", json!({ "id": run["id"] }));
        assert_eq!(record["report"]["kind"], "load", "{record}");
        assert_eq!(record["report"]["report"], report);
    }
}
