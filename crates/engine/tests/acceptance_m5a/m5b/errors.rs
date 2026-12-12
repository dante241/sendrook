//! Per-request errors, failed tests and setup errors of a run (AC-08.a–h).

use sendrook_model::{
    EnvironmentSelection, Id, RunOptions, RunOutcome, RunReport, RunTotals, SendContext,
};

use super::support::*;

async fn broken(s: &Shop) -> RunReport {
    s.report(item(s.ids.broken), RunOptions::default()).await
}

fn message_arg(item: &sendrook_model::RunItem) -> Option<String> {
    item.error.as_ref()?.args.get("message").cloned()
}

#[tokio::test]
async fn ac08_a_each_sent_request_is_one_item_and_the_run_goes_on() {
    let s = shop().await;
    let report = broken(&s).await;
    let got: Vec<(String, RunOutcome)> = all_items(&report)
        .iter()
        .map(|i| (i.name.clone(), i.outcome.clone()))
        .collect();
    use RunOutcome::*;
    let want: Vec<(String, RunOutcome)> = [
        ("Missing", Failed),
        ("Down", Error),
        ("Throws", Error),
        ("Late", Error),
        ("Ping", Passed),
        ("Needs prompt", Error),
    ]
    .into_iter()
    .map(|(n, o)| (n.to_string(), o))
    .collect();
    assert_eq!(got, want);
}

#[tokio::test]
async fn ac08_b_network_and_pre_request_script_errors() {
    let s = shop().await;
    let report = broken(&s).await;
    let down = named(&report, "Down");
    assert!(error_code(down).starts_with("http."), "{:?}", down.error);
    let throws = named(&report, "Throws");
    assert_eq!(error_code(throws), "script.error");
    assert_eq!(message_arg(throws).as_deref(), Some("Error: boom"));
    // Only `Late` and `Ping` reach `/plain`: `Throws` stops in its pre-request script.
    assert_eq!(hits_on(&s.server, "/plain").len(), 2);
}

#[tokio::test]
async fn ac08_c_post_script_error_is_item_error() {
    let s = shop().await;
    let report = broken(&s).await;
    let late = named(&report, "Late");
    assert_eq!(late.outcome, RunOutcome::Error);
    assert_eq!(error_code(late), "script.error");
    assert_eq!(message_arg(late).as_deref(), Some("Error: late"));
    assert_eq!(verdicts(&late.tests), pass(&["first"]));
    assert_eq!(late.status, Some(200));
}

#[tokio::test]
async fn ac08_d_setup_error_mid_run_stops_the_run() {
    let s = shop().await;
    let report = broken(&s).await;
    let code = report.error.as_ref().map(|e| e.code.as_str());
    assert_eq!(code, Some("template.prompt_required"));
    assert_eq!(
        error_code(named(&report, "Needs prompt")),
        "template.prompt_required"
    );
    assert!(!s.received("never=1"));
}

#[tokio::test]
async fn ac08_e_totals() {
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
async fn ac08_f_strict_mode_error_stops_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        context: SendContext {
            strict: true,
            ..SendContext::default()
        },
        ..RunOptions::default()
    };
    let report = s.report(item(s.ids.stats), options).await;
    let items = all_items(&report);
    assert_eq!(items.len(), 1);
    assert_eq!(error_code(items[0]), "template.strict");
    let code = report.error.as_ref().map(|e| e.code.as_str());
    assert_eq!(code, Some("template.strict"));
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac08_g_unknown_environment_is_an_error_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        context: SendContext {
            environment: EnvironmentSelection::Id(Id::new()),
            ..SendContext::default()
        },
        ..RunOptions::default()
    };
    let e = err_of(s.run(item(s.ids.shop), options).await);
    assert_eq!(e.code(), "env.not_found");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac08_h_failed_item_fields() {
    let s = shop().await;
    let report = broken(&s).await;
    let missing = named(&report, "Missing");
    assert_eq!(missing.status, Some(404));
    assert_eq!(missing.reason.as_deref(), Some("Not Found"));
    let test = &missing.tests[0];
    assert_eq!(test.name, "found");
    assert!(!test.passed);
    assert_eq!(
        test.error.as_deref(),
        Some("expected response to have status code 200 but got 404")
    );
    assert_eq!(missing.url, format!("{}/status/404", s.server.base));
    assert_eq!(missing.method, "GET");
    assert_eq!(missing.request_id, s.ids.missing);
    assert_eq!(missing.path, "Broken / Missing");
}
