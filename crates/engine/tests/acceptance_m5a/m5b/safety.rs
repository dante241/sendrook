//! No history (AC-13.a–c) and secrets masked in items and reports (AC-14.a–e).

use sendrook_engine::CancellationToken;
use sendrook_model::{
    ConsoleFilter, EnvironmentSelection, HistoryQuery, RunItem, RunOptions, RunReport, SendContext,
};
use sendrook_report as report;
use serde_json::Value;

use super::support::*;

fn history_query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 0,
    }
}

async fn history_count(s: &Shop) -> usize {
    s.engine.history_idle().await;
    s.engine
        .history_list(history_query())
        .await
        .unwrap()
        .entries
        .len()
}

fn two_iterations() -> RunOptions {
    RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    }
}

fn in_env(env: sendrook_model::Id) -> RunOptions {
    RunOptions {
        context: SendContext {
            environment: EnvironmentSelection::Id(env),
            ..SendContext::default()
        },
        ..RunOptions::default()
    }
}

fn sent_value(item: &RunItem, name: &str) -> String {
    let sent = item.sent.as_ref().expect("item without sent request");
    sent_header(sent, name).value.clone()
}

/// Whether any object in `v` has the key `key`.
fn has_key(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, v)| k == key || has_key(v, key)),
        Value::Array(a) => a.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

async fn secure_shop(s: &Shop) -> RunReport {
    s.report(item(s.ids.shop), in_env(s.ids.secure)).await
}

#[tokio::test]
async fn ac13_a_a_run_writes_no_history() {
    let s = shop().await;
    s.report(item(s.ids.shop), two_iterations()).await;
    assert_eq!(history_count(&s).await, 0);
}

#[tokio::test]
async fn ac13_b_a_tab_send_still_writes_history() {
    let s = shop().await;
    s.report(item(s.ids.shop), two_iterations()).await;
    s.engine
        .send_for_tab(
            "tab-1",
            s.ids.get_customer,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(history_count(&s).await, 1);
}

#[tokio::test]
async fn ac13_c_every_send_of_a_run_has_a_console_entry() {
    let s = shop().await;
    let before = s
        .engine
        .console_list(ConsoleFilter::default())
        .entries
        .len();
    s.report(item(s.ids.shop), two_iterations()).await;
    let after = s
        .engine
        .console_list(ConsoleFilter::default())
        .entries
        .len();
    assert_eq!(after - before, 8);
}

#[tokio::test]
async fn ac14_a_secret_header_is_masked_in_sent() {
    let s = shop().await;
    let report = secure_shop(&s).await;
    let get = named(&report, "Get customer");
    assert_eq!(sent_value(get, "x-token"), "***");
    assert!(!get.sent.as_ref().unwrap().url.contains("{{"));
}

#[tokio::test]
async fn ac14_b_secret_is_masked_in_script_logs() {
    let s = shop().await;
    let report = secure_shop(&s).await;
    let get = named(&report, "Get customer");
    assert_eq!(get.script_logs[0].text, "token ***");
}

#[tokio::test]
async fn ac14_c_reports_never_contain_the_secret_or_a_body() {
    let s = shop().await;
    let report = secure_shop(&s).await;
    let json = report::run_json(&report);
    assert!(!json.to_string().contains(SECRET));
    assert!(!report::run_junit(&report).contains(SECRET));
    assert!(!has_key(&json, "body"));
}

#[tokio::test]
async fn ac14_d_plain_token_is_kept() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), in_env(s.ids.staging)).await;
    assert_eq!(
        sent_value(named(&report, "Get customer"), "x-token"),
        "t-plain"
    );
}

#[tokio::test]
async fn ac14_e_response_headers_and_timing_without_body() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), RunOptions::default()).await;
    let get = named(&report, "Get customer");
    assert!(
        get.response_headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type")),
        "{:?}",
        get.response_headers
    );
    let timing = get.timing.as_ref().expect("timing");
    assert_eq!(timing.total, get.elapsed_us);
    let keys: Vec<String> = serde_json::to_value(timing)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    for k in ["dns", "connect", "tls", "ttfb", "download", "total"] {
        assert!(keys.iter().any(|x| x == k), "{keys:?}");
    }
    assert!(!has_key(&serde_json::to_value(get).unwrap(), "body"));

    let broken = s.report(item(s.ids.broken), RunOptions::default()).await;
    let down = named(&broken, "Down");
    assert!(down.response_headers.is_empty());
    assert_eq!(down.timing, None);
}
