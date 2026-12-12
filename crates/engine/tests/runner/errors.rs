//! Errors of a run: per-item errors let the run go on, setup errors after a send stop it
//! with `report.error`, errors before any send are an `Err`.
//!
//! Clause map:
//! - AC-08.a: `Broken` → 6 items `Missing…Needs prompt` with their outcomes
//! - AC-08.b: `Down` `http.*`; `Throws` `script.error` "Error: boom", never sent
//! - AC-08.c: `Late` error `script.error` "Error: late", tests `[first ✓]`, status 200
//! - AC-08.d: `report.error` = item `Needs prompt` error `template.prompt_required`;
//!   `never=1` not sent
//! - AC-08.e: totals of `Broken`
//! - AC-08.f: `strict` + `Stats` → item and report error `template.strict`, nothing sent
//! - AC-08.g: unknown environment → `env.not_found` before any send
//! - AC-08.h: fields of item `Missing`
//! - AC-08 row: `secret.locked` after a send stops the run like `template.strict`

use sendrook_model::{
    EnvironmentSelection, Id, RunOptions, RunOutcome, RunTarget, RunTotals, SendContext,
};

use crate::support::data_scope::{hits_on, query_of};
use crate::support::run::*;

async fn broken(s: &Shop) -> sendrook_model::RunReport {
    s.report_of(s.collection("Broken")).await
}

fn error_code(item: &sendrook_model::RunItem) -> &str {
    item.error.as_ref().map(|e| e.code.as_str()).unwrap_or("")
}

fn error_message(item: &sendrook_model::RunItem) -> Option<&str> {
    item.error
        .as_ref()
        .and_then(|e| e.args.get("message"))
        .map(String::as_str)
}

#[tokio::test]
async fn ac08_a_item_errors_do_not_stop_the_run() {
    let s = shop().await;
    let report = broken(&s).await;
    let got: Vec<(&str, RunOutcome)> = items(&report)
        .iter()
        .map(|i| (i.name.as_str(), i.outcome))
        .collect();
    assert_eq!(
        got,
        [
            ("Missing", RunOutcome::Failed),
            ("Down", RunOutcome::Error),
            ("Throws", RunOutcome::Error),
            ("Late", RunOutcome::Error),
            ("Ping", RunOutcome::Passed),
            ("Needs prompt", RunOutcome::Error),
        ]
    );
}

#[tokio::test]
async fn ac08_b_network_and_pre_request_errors_are_item_errors() {
    let s = shop().await;
    let report = broken(&s).await;
    let down = item(&report, 0, "Down");
    assert!(error_code(down).starts_with("http."), "{:?}", down.error);
    let throws = item(&report, 0, "Throws");
    assert_eq!(error_code(throws), "script.error");
    assert_eq!(error_message(throws), Some("Error: boom"));
    // `/plain` (no query) is shared by `Throws`, `Late` and `Ping`: only the last two got there.
    let plain: Vec<_> = hits_on(&s.server, "/plain")
        .into_iter()
        .filter(|h| h.query().is_empty())
        .collect();
    assert_eq!(plain.len(), 2);
}

#[tokio::test]
async fn ac08_c_post_response_script_error_is_an_item_error() {
    let s = shop().await;
    let report = broken(&s).await;
    let late = item(&report, 0, "Late");
    assert_eq!(late.outcome, RunOutcome::Error);
    assert_eq!(error_code(late), "script.error");
    assert_eq!(error_message(late), Some("Error: late"));
    let tests: Vec<(&str, bool)> = late
        .tests
        .iter()
        .map(|t| (t.name.as_str(), t.passed))
        .collect();
    assert_eq!(tests, [("first", true)]);
    assert_eq!(late.status, Some(200));
}

#[tokio::test]
async fn ac08_d_setup_error_after_a_send_stops_the_run() {
    let s = shop().await;
    let report = broken(&s).await;
    assert_eq!(
        report.error.as_ref().map(|e| e.code.as_str()),
        Some("template.prompt_required")
    );
    assert_eq!(
        error_code(item(&report, 0, "Needs prompt")),
        "template.prompt_required"
    );
    assert!(
        s.server
            .hits()
            .iter()
            .all(|h| query_of(h, "never").is_none()),
        "{:?}",
        s.server.paths()
    );
}

#[tokio::test]
async fn ac08_e_totals_of_broken() {
    let s = shop().await;
    let report = broken(&s).await;
    assert_eq!(
        report.totals,
        RunTotals {
            requests: 6,
            passed: 1,
            failed: 1,
            errors: 4,
            skipped: 1,
            tests: 3,
            tests_passed: 2,
            tests_failed: 1,
        }
    );
}

#[tokio::test]
async fn ac08_f_strict_template_error_stops_before_the_wire() {
    let s = shop().await;
    let options = RunOptions {
        context: SendContext {
            strict: true,
            ..SendContext::default()
        },
        ..RunOptions::default()
    };
    let report = s.report(RunTarget::Item(s.req("Stats")), options).await;
    let all = items(&report);
    assert_eq!(all.len(), 1);
    assert_eq!(error_code(all[0]), "template.strict");
    assert_eq!(
        report.error.as_ref().map(|e| e.code.as_str()),
        Some("template.strict")
    );
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac08_locked_secret_store_mid_run_stops_the_run() {
    let s = shop().await;
    let engine = s.locked_engine().await;
    let options = RunOptions {
        requests: Some(s.reqs(&["Stats", "Get customer", "Binary"])),
        ..with_env(s.env("Secure"))
    };
    let (tx, _rx) = sendrook_engine::mpsc::channel(64);
    let report = engine
        .run_collection(
            RunTarget::Item(s.collection("Shop")),
            options,
            tx,
            sendrook_engine::CancellationToken::new(),
        )
        .await
        .expect("run failed");
    assert_eq!(names(&report), ["Stats", "Get customer"]);
    let get = item(&report, 0, "Get customer");
    assert_eq!(error_code(get), "secret.locked");
    assert_eq!(
        report.error.as_ref().map(|e| e.code.as_str()),
        Some("secret.locked")
    );
    assert_eq!(report.totals.skipped, 1);
    assert_eq!(s.server.count_path("/bin"), 0);
}

#[tokio::test]
async fn ac08_g_unknown_environment_fails_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        context: SendContext {
            environment: EnvironmentSelection::Id(Id::new()),
            ..SendContext::default()
        },
        ..RunOptions::default()
    };
    let (code, _) = early_err(s.run(RunTarget::Item(s.collection("Shop")), options).await);
    assert_eq!(code, "env.not_found");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac08_h_fields_of_a_failed_item() {
    let s = shop().await;
    let report = broken(&s).await;
    let missing = item(&report, 0, "Missing");
    assert_eq!(missing.status, Some(404));
    assert_eq!(missing.reason.as_deref(), Some("Not Found"));
    let first = &missing.tests[0];
    assert_eq!(first.name, "found");
    assert!(!first.passed);
    assert_eq!(
        first.error.as_deref(),
        Some("expected response to have status code 200 but got 404")
    );
    assert_eq!(missing.url, format!("{}/status/404", s.server.base));
    assert_eq!(missing.method, "GET");
    assert_eq!(missing.request_id, s.req("Missing"));
    assert_eq!(missing.path, "Broken / Missing");
}
