//! What a run leaves behind and what it shows: no history, one console entry per send,
//! secrets masked in the report, the trust gate of an untrusted workspace.
//!
//! Clause map:
//! - AC-13.a: run of `Shop` (2 iterations) adds no history entry
//! - AC-13.b: a `send_for_tab` afterwards adds one
//! - AC-13.c: one console entry per send of the run
//! - AC-14.a: `Secure` → `sent` URL resolved, `x-token` = `***`
//! - AC-14.b: `script_logs[0].text = "token ***"`
//! - AC-14.c: `run_json` text and `run_junit` hold no `s3cret`; JSON has no `body` key
//! - AC-14.d: `Staging` → `x-token` = `t-plain`
//! - AC-14.e: `response_headers` in wire order, `timing` with every key; `Down` has none
//! - AC-14 row: a secret echoed in a response header, or in the error/warning args of a
//!   script, is `***`; an item without response hides the credentials typed in its URL
//! - AC-15.a: untrusted, `Ask` + `Shop` → `workspace.trust_required`, nothing sent
//! - AC-15.b: untrusted, `Skip` → `script.skipped_untrusted` on scripted items, no tests
//! - AC-15.c: untrusted, `Run` → test `status 200` ran
//! - AC-15.d: untrusted, `Ask` + `Slow` (no script) → `Ok`, 2 items
//! - AC-15 row: untrusted, `Ask` + a request whose dependency has scripts → `Err`

use sendrook_engine::CancellationToken;
use sendrook_model::{
    ConsoleFilter, HistoryQuery, KeyValue, RequestEdit, RunItem, RunOptions, RunOutcome, RunTarget,
    SendContext, UntrustedScripts,
};
use sendrook_report as report;
use serde_json::Value;

use crate::support::data_scope::{post, pre};
use crate::support::run::*;

/// `Ping` run alone in `Secure` after its scripts were replaced by `scripts`.
async fn ping_with(s: &Shop, scripts: sendrook_model::Scripts) -> RunItem {
    let ping = s.req("Ping");
    s.engine
        .edit_request(ping, RequestEdit::Scripts(scripts))
        .await
        .unwrap();
    let report = s
        .report(RunTarget::Item(ping), with_env(s.env("Secure")))
        .await;
    items(&report)[0].clone()
}

const LEAK: &str = r#"throw new Error("leak " + pm.environment.get("token"));"#;

async fn history_len(s: &Shop) -> usize {
    s.engine.history_idle().await;
    s.engine
        .history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 200,
        })
        .await
        .unwrap()
        .entries
        .len()
}

fn console_len(s: &Shop) -> usize {
    s.engine
        .console_list(ConsoleFilter::default())
        .entries
        .len()
}

fn sent_header(item: &RunItem, name: &str) -> String {
    let sent = item.sent.as_ref().expect("item without sent request");
    sent.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no sent header {name}"))
        .value
        .clone()
}

/// Every object key anywhere in `value`.
fn all_keys(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                out.push(k.clone());
                all_keys(v, out);
            }
        }
        Value::Array(list) => list.iter().for_each(|v| all_keys(v, out)),
        _ => {}
    }
}

#[tokio::test]
async fn ac13_a_b_a_run_writes_no_history() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    s.report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    assert_eq!(history_len(&s).await, 0);

    s.engine
        .send_for_tab(
            "tab-1",
            s.req("Get customer"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    assert_eq!(history_len(&s).await, 1);
}

#[tokio::test]
async fn ac13_c_each_send_of_the_run_has_a_console_entry() {
    let s = shop().await;
    let before = console_len(&s);
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    s.report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    assert_eq!(console_len(&s), before + 8);
}

#[tokio::test]
async fn ac14_a_b_secrets_are_masked_in_sent_and_logs() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_env(s.env("Secure")),
        )
        .await;
    let get = item(&report, 0, "Get customer");
    assert_eq!(sent_header(get, "x-token"), "***");
    let url = &get.sent.as_ref().unwrap().url;
    assert_eq!(url, &format!("{}/customers/anon", s.server.base));
    assert_eq!(get.script_logs[0].text, "token ***");
}

#[tokio::test]
async fn ac14_c_reports_never_hold_the_secret_nor_a_body() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_env(s.env("Secure")),
        )
        .await;
    let json = report::run_json(&report);
    assert!(!json.to_string().contains(SECRET), "{json}");
    let junit = report::run_junit(&report);
    assert!(!junit.contains(SECRET), "{junit}");
    let mut keys = Vec::new();
    all_keys(&json, &mut keys);
    assert!(!keys.iter().any(|k| k == "body"), "{keys:?}");
}

#[tokio::test]
async fn ac14_d_plain_values_stay_visible() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_env(s.env("Staging")),
        )
        .await;
    assert_eq!(
        sent_header(item(&report, 0, "Get customer"), "x-token"),
        "t-plain"
    );
}

#[tokio::test]
async fn ac14_e_response_headers_and_timing_of_items() {
    let s = shop().await;
    let report = s.report_of(s.collection("Shop")).await;
    let get = item(&report, 0, "Get customer");
    assert!(
        get.response_headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type")),
        "{:?}",
        get.response_headers
    );
    // Same names, same order as a plain send of the request gets on the wire.
    let direct = s
        .engine
        .execute(
            s.req("Get customer"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let sendrook_engine::ExecutionResult::Completed { response, .. } = direct else {
        panic!("cancelled");
    };
    let wire: Vec<&str> = response.headers.iter().map(|(n, _)| n.as_str()).collect();
    let got: Vec<&str> = get
        .response_headers
        .iter()
        .map(|h| h.name.as_str())
        .collect();
    assert_eq!(got, wire);

    let timing = get.timing.as_ref().expect("timing of a response");
    assert_eq!(timing.total, get.elapsed_us);
    let item_json = serde_json::to_value(get).unwrap();
    let timing_keys: Vec<&str> = item_json["timing"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    for key in ["dns", "connect", "tls", "ttfb", "download", "total"] {
        assert!(timing_keys.contains(&key), "{timing_keys:?}");
    }
    assert!(item_json.get("body").is_none());

    let broken = s.report_of(s.collection("Broken")).await;
    let down = item(&broken, 0, "Down");
    assert!(down.response_headers.is_empty());
    assert_eq!(down.timing, None);
}

#[tokio::test]
async fn ac14_secret_echoed_in_a_response_header_is_masked() {
    let s = shop().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            with_env(s.env("Secure")),
        )
        .await;
    let get = item(&report, 0, "Get customer");
    let seen = (get.response_headers.iter())
        .find(|h| h.name.eq_ignore_ascii_case("x-seen-token"))
        .expect("no x-seen-token");
    assert_eq!(seen.value, "***");
}

#[tokio::test]
async fn ac14_secret_in_a_post_response_error_is_masked() {
    let s = shop().await;
    let ping = ping_with(&s, post(LEAK)).await;
    let error = ping.error.as_ref().expect("no item error");
    assert_eq!(error.code, "script.error");
    assert_eq!(error.args["message"], "Error: leak ***");
    let warning = (ping.warnings.iter())
        .find(|d| d.code == "script.error")
        .expect("no script warning");
    assert_eq!(warning.args["message"], "Error: leak ***");
    let json = serde_json::to_string(&ping).unwrap();
    assert!(!json.contains(SECRET), "{json}");
}

#[tokio::test]
async fn ac14_secret_in_a_pre_request_error_is_masked() {
    let s = shop().await;
    let ping = ping_with(&s, pre(LEAK)).await;
    let error = ping.error.as_ref().expect("no item error");
    assert_eq!(error.code, "script.error");
    assert_eq!(error.args["message"], "Error: leak ***");
    let json = serde_json::to_string(&ping).unwrap();
    assert!(!json.contains(SECRET), "{json}");
}

#[tokio::test]
async fn ac14_item_without_response_hides_url_credentials() {
    let s = shop().await;
    let report = s.report_of(s.collection("Broken")).await;
    let down = item(&report, 0, "Down");
    assert!(down.status.is_none());
    let error = down.error.as_ref().expect("no item error");
    assert_eq!(error.code, "http.invalid_url");
    let json = serde_json::to_string(down).unwrap();
    for typed in DOWN_CREDENTIALS {
        assert!(!json.contains(typed), "{json}");
    }
    assert!(
        down.url.starts_with("http://127.0.0.1:99999/"),
        "{}",
        down.url
    );
}

#[tokio::test]
async fn ac15_ask_mode_counts_the_scripts_of_dependencies() {
    let s = shop_untrusted().await;
    let stats = s.req("Stats");
    let status = KeyValue::new(
        "x-status",
        r#"{{response("Get customer", "missing").status}}"#,
    );
    s.engine
        .edit_request(stats, RequestEdit::Headers(vec![status]))
        .await
        .unwrap();
    let (code, _) = early_err(
        s.run(RunTarget::Item(stats), mode(UntrustedScripts::Ask))
            .await,
    );
    assert_eq!(code, "workspace.trust_required");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_a_ask_mode_gates_the_whole_run_before_sending() {
    let s = shop_untrusted().await;
    let (code, _) = early_err(
        s.run(
            RunTarget::Item(s.collection("Shop")),
            mode(UntrustedScripts::Ask),
        )
        .await,
    );
    assert_eq!(code, "workspace.trust_required");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_b_skip_mode_sends_without_scripts() {
    let s = shop_untrusted().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            mode(UntrustedScripts::Skip),
        )
        .await;
    for name in ["Get customer", "Create order"] {
        let i = item(&report, 0, name);
        assert!(
            codes(&i.warnings).contains(&"script.skipped_untrusted"),
            "{name}: {:?}",
            i.warnings
        );
        assert!(i.tests.is_empty(), "{name}");
        assert_eq!(i.outcome, RunOutcome::Passed, "{name}");
    }
    for name in ["Stats", "Binary"] {
        let i = item(&report, 0, name);
        assert!(
            !codes(&i.warnings).contains(&"script.skipped_untrusted"),
            "{name}: {:?}",
            i.warnings
        );
    }
}

#[tokio::test]
async fn ac15_c_run_mode_runs_the_scripts() {
    let s = shop_untrusted().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Shop")),
            mode(UntrustedScripts::Run),
        )
        .await;
    let get = item(&report, 0, "Get customer");
    assert!(
        get.tests.iter().any(|t| t.name == "status 200" && t.passed),
        "{:?}",
        get.tests
    );
}

#[tokio::test]
async fn ac15_d_ask_mode_without_scripts_runs() {
    let s = shop_untrusted().await;
    let report = s
        .report(
            RunTarget::Item(s.collection("Slow")),
            mode(UntrustedScripts::Ask),
        )
        .await;
    assert_eq!(items(&report).len(), 2);
}
