//! Errors before a run starts are a synchronous `Err` of `run_start`: no event on
//! `run://<run_id>`, nothing sent, the slot of the window left free.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::support::*;

/// `run_start` of `requests` with `opts` overrides that must fail; asserts no event
/// arrives and nothing is sent, and returns the error.
fn refused(f: &Fx, requests: &[&sendrook_model::Id], patch: Value) -> Value {
    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let mut opts = options(requests, 1);
    for (k, v) in patch.as_object().unwrap() {
        opts[k] = v.clone();
    }
    let e = err(&f.runner, "run_start", start_args(&id, &f.ws.shop, opts));
    thread::sleep(Duration::from_millis(500));
    assert!(events.lock().unwrap().is_empty(), "no run event: {e}");
    assert!(f.srv.paths().is_empty(), "nothing sent: {e}");
    e
}

/// A run of `requests` with `answers` on a new run id that ends in `Completed`.
fn completes(f: &Fx, requests: &[&sendrook_model::Id], answers: Value) {
    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let mut opts = options(requests, 1);
    opts["prompt_answers"] = answers;
    ok(&f.runner, "run_start", start_args(&id, &f.ws.shop, opts));
    let all = finished(&events);
    assert!(all.last().unwrap().get("Completed").is_some(), "{all:?}");
}

#[test]
fn ac21_c_two_close_run_starts_one_succeeds_the_other_is_run_busy() {
    let f = fx(true);
    let calls: Vec<_> = (0..2)
        .map(|_| {
            let (w, id) = (f.runner.clone(), run_id());
            let events = record(&w, &format!("run://{id}"));
            let args = start_args(&id, &f.ws.shop, options(&[&f.ws.slow], 1));
            (events, thread::spawn(move || invoke(&w, "run_start", args)))
        })
        .collect();
    let results: Vec<_> = calls
        .into_iter()
        .map(|(events, call)| (events, call.join().unwrap()))
        .collect();
    assert_eq!(results.iter().filter(|(_, r)| r.is_ok()).count(), 1);
    let (busy_events, busy) = results.iter().find(|(_, r)| r.is_err()).unwrap();
    assert_eq!(busy.as_ref().unwrap_err()["code"], "run.busy");

    let e = refused_while_running(&f);
    assert_eq!(e["code"], "run.busy", "{e}");
    assert_eq!(ok(&f.runner, "run_cancel", json!({})), true);
    let (running, _) = results.iter().find(|(_, r)| r.is_ok()).unwrap();
    finished(running);
    assert!(
        busy_events.lock().unwrap().is_empty(),
        "no event for the refused run"
    );
}

/// A third `run_start` while the first still runs.
fn refused_while_running(f: &Fx) -> Value {
    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let args = start_args(&id, &f.ws.shop, options(&[&f.ws.get_json], 1));
    let e = err(&f.runner, "run_start", args);
    thread::sleep(Duration::from_millis(300));
    assert!(events.lock().unwrap().is_empty(), "no run event: {e}");
    e
}

#[test]
fn ac21_c_a_bad_data_file_is_a_run_data_error_and_frees_the_slot() {
    let f = fx(true);
    let missing = f.ws.dir.path().join("missing.csv");
    let e = refused(&f, &[&f.ws.get_json], json!({ "data_path": missing }));
    let code = e["code"].as_str().unwrap();
    assert!(code.starts_with("run.data_"), "{e}");
    completes(&f, &[&f.ws.get_json], json!({}));
}

#[test]
fn ac21_c_a_bad_run_id_is_refused_like_a_bad_tab_id() {
    let f = fx(true);
    let bad = "../run id";
    let send = json!({ "tabId": bad, "id": f.ws.get_json, "promptAnswers": {}, "remember": false });
    let tab = err(&f.h.main, "request_send", send);
    let args = start_args(bad, &f.ws.shop, options(&[&f.ws.get_json], 1));
    let e = err(&f.runner, "run_start", args);
    assert_eq!(e["code"], tab["code"], "{e}");
    assert!(f.srv.paths().is_empty());
}

#[test]
fn ac26_a_an_untrusted_workspace_with_scripts_is_trust_required() {
    let f = fx(false);
    let e = refused(&f, &[&f.ws.scripted], json!({}));
    assert_eq!(e["code"], "workspace.trust_required", "{e}");
}

#[test]
fn ac26_c_prompt_variables_are_prompt_required_with_every_field_then_run_with_answers() {
    let f = fx(true);
    let e = refused(&f, &[&f.ws.prompted, &f.ws.get_json], json!({}));
    assert_eq!(e["code"], "template.prompt_required", "{e}");
    assert_eq!(e["detail"]["keys"], "order_id", "{e}");
    assert_eq!(e["detail"]["default:order_id"], "A1", "{e}");

    completes(
        &f,
        &[&f.ws.prompted, &f.ws.get_json],
        json!({ "order_id": "B2" }),
    );
    assert_eq!(f.srv.paths(), ["/orders/B2", "/json"]);
}
