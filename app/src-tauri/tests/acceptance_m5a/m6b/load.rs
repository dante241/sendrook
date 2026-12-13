//! Load commands of the LoadTest window over IPC: `load_check` (AC-02.e, f), saved load
//! tests and their `settings://changed` (AC-05.f), `load_start` / `load_cancel` and the
//! recorded run (AC-09.a–f), report name, export and the report folder (AC-10.a–e).

use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::i18n::Translator;
use sendrook_model::{LoadReport, ReportKind};
use serde_json::{Value, json};

use super::support::*;

type Sink = std::sync::Arc<std::sync::Mutex<Vec<Value>>>;

fn check(w: &Window, target: sendrook_model::Id, spec: Value) -> Result<Value, Value> {
    invoke(
        w,
        "load_check",
        json!({ "target": item(target), "spec": spec }),
    )
}

fn start(w: &Window, id: &str, target: sendrook_model::Id, spec: Value) -> Result<Value, Value> {
    invoke(
        w,
        "load_start",
        json!({ "runId": id, "target": item(target), "spec": spec }),
    )
}

fn is_end(v: &Value) -> bool {
    v.get("Completed").is_some() || v.get("Failed").is_some()
}

/// Waits (up to 30 s) for the end event and returns every event.
fn finished(events: &Sink) -> Vec<Value> {
    let start = Instant::now();
    loop {
        let now = events.lock().unwrap().clone();
        if now.iter().any(is_end) {
            return now;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no end event: {now:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn event_kind(v: &Value) -> Option<&str> {
    v.get("Event")?["event"]["kind"].as_str()
}

/// Runs `{2, 4, 2s, 0}` on `Health` in `w` to the end; returns the events.
fn run_short(fx: &OpsFx, w: &Window) -> Vec<Value> {
    let id = run_id();
    let events = on_window(w, &format!("load://{id}"));
    start(
        w,
        &id,
        fx.ws.health,
        spec("2", "4", "2s", "0", Some("Staging")),
    )
    .unwrap();
    finished(&events)
}

fn report_of(events: &[Value]) -> LoadReport {
    let v = events
        .iter()
        .find_map(|e| e.get("Completed"))
        .expect("Completed");
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn ac02_e_check_warns_on_remote_target_without_sending() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.list_orders));
    let plan = check(
        &lt,
        fx.ws.list_orders,
        spec("10", "", "30s", "0s", Some("Remote")),
    )
    .unwrap();
    let warnings = plan["warnings"].as_array().unwrap();
    let remote = warnings
        .iter()
        .find(|d| d["code"] == "load.remote_target")
        .unwrap_or_else(|| panic!("no remote warning: {plan}"));
    assert_eq!(remote["args"]["host"], REMOTE_HOST);
    let plan = check(
        &lt,
        fx.ws.list_orders,
        spec("10", "", "30s", "0s", Some("Staging")),
    )
    .unwrap();
    assert!(
        !plan["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "load.remote_target")
    );
    assert_eq!(fx.server.count(), 0);
}

#[test]
fn ac02_f_check_error_names_the_field() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.list_orders));
    let e = check(&lt, fx.ws.list_orders, spec("abc", "", "30s", "0s", None)).unwrap_err();
    assert_eq!(
        (code(&e), e["detail"]["field"].clone()),
        ("load.invalid".into(), json!("vus"))
    );
    let e = check(&lt, fx.ws.list_orders, spec("10", "", "2x", "0s", None)).unwrap_err();
    assert_eq!(e["detail"]["field"], "duration");
    let e = check(&lt, fx.ws.list_orders, spec("101", "", "30s", "0s", None)).unwrap_err();
    assert_eq!(code(&e), "load.cap_exceeded");
    assert_eq!(e["detail"]["field"], "vus");
    let max_vus = sendrook_engine::load::MAX_VUS.to_string();
    assert_eq!(e["detail"]["max"], max_vus);

    let long = spec("10", "", "11m", "0s", None);
    let e = check(&lt, fx.ws.list_orders, long.clone()).unwrap_err();
    assert_eq!(code(&e), "load.cap_exceeded");
    assert_eq!(e["detail"]["field"], "duration");
    let config = sendrook_engine::load::spec_config(&serde_json::from_value(long).unwrap());
    let engine_max = match sendrook_engine::load::validate(&config.unwrap()) {
        Err(sendrook_engine::EngineError::LoadCapExceeded { max, .. }) => max,
        other => panic!("the engine accepts 11m: {other:?}"),
    };
    assert_eq!(e["detail"]["max"], engine_max);
}

#[test]
fn ac05_f_load_test_save_and_delete_notify_every_window_once() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.orders));
    let (on_main, on_lt) = (
        on_window(&fx.main, "settings://changed"),
        on_window(&lt, "settings://changed"),
    );
    let spike = fx.spike();
    let saved = ok(&lt, "load_test_save", json!({ "test": spike }));
    for sink in [&on_main, &on_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].to_string().contains("Checkout spike"), "{}", got[0]);
    }
    let listed = ok(&lt, "load_test_list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    ok(&lt, "load_test_delete", json!({ "id": saved["id"] }));
    for sink in [&on_main, &on_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(!got[1].to_string().contains("Checkout spike"), "{}", got[1]);
    }
    let mut blank = fx.spike();
    blank["name"] = json!("  ");
    let e = err(&lt, "load_test_save", json!({ "test": blank }));
    assert_eq!(code(&e), "saved.name_required");
    assert_eq!(settled(&on_main).len(), 2);
    assert_eq!(settled(&on_lt).len(), 2);
}

#[test]
fn ac09_a_start_streams_started_ticks_and_completed() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let events = run_short(&fx, &lt);
    assert_eq!(event_kind(&events[0]), Some("started"), "{events:?}");
    let ticks = events
        .iter()
        .filter(|e| event_kind(e) == Some("tick"))
        .count();
    assert!(ticks >= 2, "{events:?}");
    let last = events.last().unwrap();
    let requests = last["Completed"]["totals"]["requests"].as_u64().unwrap();
    assert!((6..=10).contains(&requests), "{requests}");
}

#[test]
fn ac09_b_every_event_carries_its_axis() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let events = run_short(&fx, &lt);
    let mut y_max = 0.0;
    for e in events.iter().filter_map(|e| e.get("Event")) {
        let axis = &e["axis"];
        let last = axis["x_ticks"].as_array().unwrap().last().unwrap().clone();
        assert!(last["at_ms"].as_u64().unwrap() <= 2000, "{axis}");
        if e["event"]["kind"] == "tick" {
            let y = axis["y_max"].as_f64().unwrap();
            assert!(y >= y_max, "y_max fell: {y} < {y_max}");
            y_max = y;
        }
    }
}

#[test]
fn ac09_c_preflight_errors_are_synchronous_and_silent() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let cases = [
        (
            fx.ws.health,
            spec("101", "", "2s", "0", Some("Staging")),
            "load.cap_exceeded",
        ),
        (
            fx.ws.health,
            spec("2", "", "2s", "0", Some("Nope")),
            "env.not_found",
        ),
        (
            fx.ws.prompted,
            spec("1", "", "1s", "0", Some("Staging")),
            "template.prompt_required",
        ),
        (
            fx.ws.health,
            spec("x", "", "2s", "0", Some("Staging")),
            "load.invalid",
        ),
    ];
    for (target, s, want) in cases {
        let id = run_id();
        let events = on_window(&lt, &format!("load://{id}"));
        let e = start(&lt, &id, target, s).unwrap_err();
        assert_eq!(code(&e), want, "{e}");
        assert!(settled(&events).is_empty());
    }
    assert_eq!(fx.server.count(), 0);
    let events = run_short(&fx, &lt);
    assert!(events.last().unwrap().get("Completed").is_some());
}

#[test]
fn ac09_d_second_start_is_busy() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let id = run_id();
    let events = on_window(&lt, &format!("load://{id}"));
    start(
        &lt,
        &id,
        fx.ws.health,
        spec("2", "4", "2s", "0", Some("Staging")),
    )
    .unwrap();
    let e = start(
        &lt,
        &run_id(),
        fx.ws.health,
        spec("2", "4", "2s", "0", Some("Staging")),
    )
    .unwrap_err();
    assert_eq!(code(&e), "load.busy");
    let all = finished(&events);
    assert!(all.last().unwrap().get("Completed").is_some(), "{all:?}");
}

#[test]
fn ac09_e_cancel_while_waiting_and_when_idle() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.slow));
    assert_eq!(ok(&lt, "load_cancel", json!({})), json!(false));
    let id = run_id();
    let events = on_window(&lt, &format!("load://{id}"));
    start(
        &lt,
        &id,
        fx.ws.slow,
        spec("1", "", "30s", "0", Some("Staging")),
    )
    .unwrap();
    fx.server.wait_path("/slow");
    let at = Instant::now();
    assert_eq!(ok(&lt, "load_cancel", json!({})), json!(true));
    let all = finished(&events);
    assert!(at.elapsed() <= Duration::from_secs(1), "{:?}", at.elapsed());
    assert_eq!(all.last().unwrap()["Completed"]["cancelled"], true);
}

#[test]
fn ac09_f_finished_load_is_recorded() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let events = run_short(&fx, &lt);
    let report = report_of(&events);
    thread::sleep(Duration::from_millis(300));
    let query = json!({ "query": { "monitor_id": null, "kind": "load", "limit": 0 } });
    let runs = ok(&lt, "run_history_list", query);
    let runs = runs.as_array().unwrap();
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["source"], "load");
    let record = ok(&lt, "run_history_get", json!({ "id": runs[0]["id"] }));
    assert_eq!(record["report"]["kind"], "load");
    let got: LoadReport = serde_json::from_value(record["report"]["report"].clone()).unwrap();
    assert_eq!(got, report);
}

#[test]
fn ac10_a_report_name_is_slug_load_stamp() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    run_short(&fx, &lt);
    let re = |name: &str, ext: &str| {
        let Some(stem) = name.strip_suffix(&format!(".{ext}")) else {
            return false;
        };
        let Some((slug, stamp)) = stem.rsplit_once("-load-") else {
            return false;
        };
        let b = stamp.as_bytes();
        !slug.is_empty()
            && slug
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            && b.len() == 15
            && b.iter().enumerate().all(|(i, c)| {
                if i == 8 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            })
    };
    for (kind, ext) in [("html", "html"), ("json", "json")] {
        let name = ok(&lt, "load_report_name", json!({ "kind": kind }));
        assert!(re(name.as_str().unwrap(), ext), "{name}");
    }
}

#[test]
fn ac10_b_export_json_default_path_and_html_language() {
    let fx = ops_fx_lang(Some("vi"));
    let lt = fx.loadtest(Some(fx.ws.health));
    let events = run_short(&fx, &lt);
    let report = report_of(&events);
    let name = ok(&lt, "load_report_name", json!({ "kind": "json" }));
    let written = ok(&lt, "load_export", json!({ "kind": "json", "path": null }));
    let written = PathBuf::from(written.as_str().unwrap());
    // The engine reports the canonical root (temp dirs may sit behind a link, like
    // `/var` → `/private/var` on macOS).
    assert_eq!(
        written,
        fs::canonicalize(fx.ws.root())
            .unwrap()
            .join("sendrook-reports")
            .join(name.as_str().unwrap())
    );
    let dir = tempfile::tempdir().unwrap();
    let want = dir.path().join("want.json");
    sendrook_engine::report::write_load_report(
        &report,
        ReportKind::Json,
        &want,
        &Translator::new("vi"),
    )
    .unwrap();
    assert_eq!(fs::read(&written).unwrap(), fs::read(&want).unwrap());

    let to = dir.path().join("out.html");
    ok(&lt, "load_export", json!({ "kind": "html", "path": to }));
    let html = fs::read_to_string(&to).unwrap();
    assert!(
        html.starts_with("<!doctype html>"),
        "{}",
        &html[..80.min(html.len())]
    );
    assert!(
        html.contains("<html lang=\"vi\""),
        "{}",
        &html[..200.min(html.len())]
    );
}

#[test]
fn ac10_c_no_report_and_unsupported_kind() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let e = err(&lt, "load_export", json!({ "kind": "json", "path": null }));
    assert_eq!(code(&e), "load.no_report");
    run_short(&fx, &lt);
    let e = err(&lt, "load_export", json!({ "kind": "junit", "path": null }));
    assert_eq!(code(&e), "report.unsupported");
}

#[test]
fn ac10_d_report_list_is_html_newest_first() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    assert_eq!(ok(&lt, "load_report_list", json!({})), json!([]));
    let dir = fx.ws.root().join("sendrook-reports");
    fs::create_dir_all(dir.join("nested")).unwrap();
    fs::write(dir.join("older.html"), "<!doctype html>").unwrap();
    thread::sleep(Duration::from_millis(1100));
    fs::write(dir.join("newer.html"), "<!doctype html><p>x</p>").unwrap();
    fs::write(dir.join("results.json"), "{}").unwrap();
    fs::write(dir.join("nested/deep.html"), "x").unwrap();
    let list = ok(&lt, "load_report_list", json!({}));
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["newer.html", "older.html"]);
    assert_eq!(list[0]["size"], 23);
    assert!(
        list[0]["modified_unix_ms"].as_u64().unwrap()
            >= list[1]["modified_unix_ms"].as_u64().unwrap()
    );
}

#[test]
fn ac10_e_report_open_refuses_paths_and_unknown_names() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.health));
    let dir = fx.ws.root().join("sendrook-reports");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("x.json"), "{}").unwrap();
    for name in ["../x.html", "a/b.html", "a\\b.html"] {
        let e = err(&lt, "load_report_open", json!({ "name": name }));
        assert_eq!(code(&e), "workspace.path_outside", "{name}: {e}");
    }
    for name in ["x.json", "missing.html"] {
        let e = err(&lt, "load_report_open", json!({ "name": name }));
        assert_eq!(code(&e), "saved.not_found", "{name}: {e}");
        assert_eq!(e["detail"]["id"], name);
    }
}
