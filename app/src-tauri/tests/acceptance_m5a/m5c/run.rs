//! Runs started from the runner window (AC-21.a–c, AC-22.a, d), Open Request (AC-24.b, c),
//! the report export (AC-25.b, c) and the trust / prompt gate before a run (AC-26.a–c).

use std::fs;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::support::*;

fn history_count(w: &Window) -> usize {
    let page = ok(
        w,
        "history_list",
        json!({ "query": { "text": null, "request_id": null, "before": null, "limit": 100 } }),
    );
    page["entries"].as_array().map(Vec::len).unwrap_or(0)
}

fn kinds(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|e| match e.get("Event") {
            Some(ev) => ev["kind"].as_str().unwrap_or_default().to_string(),
            None if e.get("Completed").is_some() => "Completed".into(),
            None => "Failed".into(),
        })
        .collect()
}

fn report(events: &[Value]) -> Value {
    events
        .iter()
        .find_map(|e| e.get("Completed").cloned())
        .unwrap_or_else(|| panic!("no Completed: {events:?}"))
}

/// Runs `requests` of `Shop` to the end from the runner; returns the events.
fn run_to_end(fx: &RunnerFx, requests: &[sendrook_model::Id], iterations: u32) -> Vec<Value> {
    let id = run_id();
    let (r, events) = start(
        &fx.runner,
        &id,
        fx.shop.shop,
        &options(requests, iterations),
    );
    assert_eq!(r, Ok(Value::Null), "run_start");
    finished(&events)
}

#[test]
fn ac21_a_events_reach_the_caller_then_exactly_one_end() {
    let fx = runner_fx();
    let events = run_to_end(&fx, &[fx.shop.get_json], 1);
    let kinds = kinds(&events);
    assert_eq!(
        kinds.first().map(String::as_str),
        Some("started"),
        "{kinds:?}"
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|k| *k == "Completed" || *k == "Failed")
            .count(),
        1
    );
    assert_eq!(
        kinds.last().map(String::as_str),
        Some("Completed"),
        "{kinds:?}"
    );
    assert!(kinds.contains(&"request_done".to_string()), "{kinds:?}");
}

#[test]
fn ac21_b_server_gets_the_chosen_order_times_iterations_no_history() {
    let fx = runner_fx();
    let before = history_count(&fx.h.main);
    run_to_end(&fx, &[fx.shop.status, fx.shop.get_json], 2);
    assert_eq!(
        fx.shop.paths.all(),
        ["/status/200", "/json", "/status/200", "/json"]
    );
    assert_eq!(history_count(&fx.h.main), before, "a run writes no history");
}

#[test]
fn ac21_c_second_start_is_busy_and_bad_data_fails_synchronously() {
    let fx = runner_fx();
    let first = run_id();
    let (r, events) = start(
        &fx.runner,
        &first,
        fx.shop.shop,
        &options(&[fx.shop.slow], 1),
    );
    assert_eq!(r, Ok(Value::Null));
    fx.shop.paths.wait_for("/slow");
    let second = run_id();
    let (r, quiet) = start(
        &fx.runner,
        &second,
        fx.shop.shop,
        &options(&[fx.shop.get_json], 1),
    );
    assert_eq!(code(&r.unwrap_err()), "run.busy");
    finished(&events);
    assert!(quiet.lock().unwrap().is_empty(), "events on a refused run");

    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("rows.csv");
    fs::write(&data, "").unwrap();
    let mut opts = options(&[fx.shop.get_json], 1);
    opts.data_path = Some(data.to_string_lossy().into_owned());
    let (r, quiet) = start(&fx.runner, &run_id(), fx.shop.shop, &opts);
    let c = code(&r.unwrap_err());
    assert!(c.starts_with("run.data_"), "{c}");
    thread::sleep(Duration::from_millis(300));
    assert!(quiet.lock().unwrap().is_empty());
}

#[test]
fn ac21_c_two_starts_at_once_exactly_one_wins() {
    let fx = runner_fx();
    let opts = options(&[fx.shop.slow], 1);
    let (a, b) = thread::scope(|s| {
        let one = s.spawn(|| start(&fx.runner, &run_id(), fx.shop.shop, &opts).0);
        let two = s.spawn(|| start(&fx.runner, &run_id(), fx.shop.shop, &opts).0);
        (one.join().unwrap(), two.join().unwrap())
    });
    let busy = [&a, &b]
        .iter()
        .filter(|r| r.as_ref().is_err_and(|e| code(e) == "run.busy"))
        .count();
    assert_eq!(
        (a.is_ok() as u8 + b.is_ok() as u8, busy),
        (1, 1),
        "{a:?} {b:?}"
    );
}

#[test]
fn ac22_a_stop_cancels_the_run() {
    let fx = runner_fx();
    let id = run_id();
    let (r, events) = start(
        &fx.runner,
        &id,
        fx.shop.shop,
        &options(&[fx.shop.slow, fx.shop.get_json], 1),
    );
    assert_eq!(r, Ok(Value::Null));
    fx.shop.paths.wait_for("/slow");
    assert_eq!(ok(&fx.runner, "run_cancel", json!({})), json!(true));
    let report = report(&finished(&events));
    assert_eq!(report["cancelled"], true, "{report}");
    assert!(!fx.shop.paths.all().contains(&"/json".to_string()));
}

#[test]
fn ac22_d_closing_the_runner_cancels_and_idle_cancel_is_false() {
    let fx = runner_fx();
    assert_eq!(ok(&fx.runner, "run_cancel", json!({})), json!(false));
    let (r, _) = start(
        &fx.runner,
        &run_id(),
        fx.shop.shop,
        &options(&[fx.shop.slow, fx.shop.get_json], 1),
    );
    assert_eq!(r, Ok(Value::Null));
    fx.shop.paths.wait_for("/slow");
    ok(&fx.runner, "window_close", json!({}));
    thread::sleep(Duration::from_millis(1800));
    assert_eq!(fx.shop.paths.all(), ["/slow"], "no new request after close");

    // The slot is free: a new runner may start at once.
    let label = open_runner(&fx.h.main, fx.shop.shop);
    let runner = window(&fx.h, &label);
    let (r, events) = start(
        &runner,
        &run_id(),
        fx.shop.shop,
        &options(&[fx.shop.get_json], 1),
    );
    assert_eq!(r, Ok(Value::Null));
    finished(&events);
}

#[test]
fn ac24_b_reveal_goes_to_the_main_window_of_the_engine() {
    let fx = runner_fx();
    let opened = on_window(&fx.h.main, "request://open");
    let r = ok(
        &fx.runner,
        "window_reveal_request",
        json!({ "requestId": fx.shop.get_json }),
    );
    assert_eq!(r, json!(true));
    let got = wait_for(&opened, |e| !e.is_empty());
    assert_eq!(got[0]["request_id"], json!(fx.shop.get_json), "{got:?}");
}

#[test]
fn ac24_c_without_a_main_window_of_the_engine_reveal_is_false() {
    let fx = runner_fx();
    // The main window moves to another workspace: the runner's engine has no main window.
    let other = shop_dir();
    open(&fx.h.main, &other.root(), true);
    assert_eq!(
        ok(
            &fx.runner,
            "window_reveal_request",
            json!({ "requestId": fx.shop.get_json })
        ),
        json!(false)
    );
}

#[test]
fn ac25_b_report_name_and_export_to_a_path_or_the_default_folder() {
    let fx = runner_fx();
    let events = run_to_end(&fx, &[fx.shop.get_json], 3);
    let report_json = report(&events);

    let name = ok(&fx.runner, "run_report_name", json!({ "kind": "junit" }));
    let name = name.as_str().unwrap().to_string();
    let (stem, ext) = name.rsplit_once('.').unwrap();
    assert_eq!(ext, "xml");
    let stamp = stem
        .rsplit_once('-')
        .map(|(a, t)| (a.rsplit_once('-').unwrap().1, t));
    let (day, time) = stamp.unwrap();
    assert!(day.len() == 8 && time.len() == 6, "{name}");
    assert!(name.starts_with("shop-"), "{name}");

    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("out").join("r.xml");
    let written = ok(
        &fx.runner,
        "run_export",
        json!({ "kind": "junit", "path": to }),
    );
    assert_eq!(
        written.as_str().map(std::path::PathBuf::from),
        Some(to.clone())
    );
    let xml = fs::read_to_string(&to).unwrap();
    assert_eq!(xml.matches("<testsuite ").count(), 3, "{xml}");
    let report: sendrook_model::RunReport = serde_json::from_value(report_json).unwrap();
    assert_eq!(xml, sendrook_report::run_junit(&report));

    let written = ok(
        &fx.runner,
        "run_export",
        json!({ "kind": "json", "path": null }),
    );
    let json_name = ok(&fx.runner, "run_report_name", json!({ "kind": "json" }));
    let want = fx
        .shop
        .root()
        .join("sendrook-reports")
        .join(json_name.as_str().unwrap());
    let got = std::path::PathBuf::from(written.as_str().unwrap());
    assert_eq!(
        dunce::canonicalize(&got).unwrap(),
        dunce::canonicalize(want).unwrap()
    );
    let doc: Value = serde_json::from_str(&fs::read_to_string(&got).unwrap()).unwrap();
    assert_eq!(doc, sendrook_report::run_json(&report));
}

#[test]
fn ac25_c_no_report_yet_is_run_no_report() {
    let fx = runner_fx();
    for (cmd, args) in [
        ("run_report_name", json!({ "kind": "junit" })),
        ("run_export", json!({ "kind": "json", "path": null })),
    ] {
        let e = invoke(&fx.runner, cmd, args).unwrap_err();
        assert_eq!(code(&e), "run.no_report", "{cmd}: {e}");
    }
}

#[test]
fn ac25_c_unwritable_export_is_run_report_write() {
    let fx = runner_fx();
    run_to_end(&fx, &[fx.shop.get_json], 1);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let to = file.join("r.xml");
    let e = invoke(
        &fx.runner,
        "run_export",
        json!({ "kind": "junit", "path": to }),
    )
    .unwrap_err();
    assert_eq!(code(&e), "run.report_write", "{e}");
    assert_eq!(e["detail"]["path"], json!(to.to_string_lossy()), "{e}");
}

/// The runner of an untrusted copy of `shop-api`.
fn untrusted() -> (AppFx, ShopDir, Window) {
    let h = app();
    let shop = shop_dir();
    let copy = shop.copy();
    open(&h.main, &copy, false);
    let label = open_runner(&h.main, shop.shop);
    let runner = window(&h, &label);
    (h, shop, runner)
}

#[test]
fn ac26_a_untrusted_scripts_refuse_the_run_before_sending() {
    let (_h, shop, runner) = untrusted();
    let (r, events) = start(
        &runner,
        &run_id(),
        shop.shop,
        &options(&[shop.get_json, shop.scripted], 1),
    );
    assert_eq!(code(&r.unwrap_err()), "workspace.trust_required");
    thread::sleep(Duration::from_millis(400));
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(shop.paths.count(), 0);
}

#[test]
fn ac26_b_trust_then_run_and_deny_then_run_without_scripts() {
    let (h, shop, runner) = untrusted();
    let opts = options(&[shop.scripted], 1);
    ok(
        &runner,
        "workspace_trust_set",
        json!({ "decision": "deny" }),
    );
    let (r, events) = start(&runner, &run_id(), shop.shop, &opts);
    assert_eq!(r, Ok(Value::Null));
    let tests = report(&finished(&events)).to_string();
    assert!(!tests.contains(r#""name":"s""#), "script ran: {tests}");

    ok(
        &runner,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let (r, events) = start(&runner, &run_id(), shop.shop, &opts);
    assert_eq!(r, Ok(Value::Null));
    let done = report(&finished(&events));
    assert!(done.to_string().contains(r#""name":"s""#), "{done}");
    drop(h);
}

#[test]
fn ac26_c_prompt_fields_of_every_chosen_request_then_answers_run() {
    let fx = runner_fx();
    let mut opts = options(&[fx.shop.get_json, fx.shop.prompted], 1);
    let (r, events) = start(&fx.runner, &run_id(), fx.shop.shop, &opts);
    let e = r.unwrap_err();
    assert_eq!(code(&e), "template.prompt_required", "{e}");
    let keys = e["detail"]["keys"].as_str().unwrap_or_default();
    assert!(keys.split(',').any(|k| k.trim() == "order_id"), "{e}");
    thread::sleep(Duration::from_millis(300));
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(fx.shop.paths.count(), 0);

    opts.prompt_answers.insert("order_id".into(), "201".into());
    let (r, events) = start(&fx.runner, &run_id(), fx.shop.shop, &opts);
    assert_eq!(r, Ok(Value::Null));
    finished(&events);
    assert_eq!(fx.shop.paths.all(), ["/json", "/status/201"]);
}
