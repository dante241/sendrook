//! Workspace trust in a run (AC-15.a–d).

use sendrook_model::{RunItem, RunOptions, RunOutcome, SendContext, UntrustedScripts};

use super::support::*;

fn in_mode(mode: UntrustedScripts) -> RunOptions {
    RunOptions {
        context: SendContext {
            untrusted_scripts: mode,
            ..SendContext::default()
        },
        ..RunOptions::default()
    }
}

#[tokio::test]
async fn ac15_a_ask_in_an_untrusted_copy_is_an_error_before_sending() {
    let s = shop().await;
    let _copy = s.open_copy().await;
    let e = err_of(
        s.run(item(s.ids.shop), in_mode(UntrustedScripts::Ask))
            .await,
    );
    assert_eq!(e.code(), "workspace.trust_required");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_b_skip_sends_without_scripts() {
    let s = shop().await;
    let _copy = s.open_copy().await;
    let report = s
        .report(item(s.ids.shop), in_mode(UntrustedScripts::Skip))
        .await;
    let skipped = |i: &RunItem| codes(&i.warnings).contains(&"script.skipped_untrusted".into());
    for name in ["Get customer", "Create order"] {
        let it = named(&report, name);
        assert!(skipped(it), "{name}: {:?}", it.warnings);
        assert!(it.tests.is_empty());
        assert_eq!(it.outcome, RunOutcome::Passed);
    }
    for name in ["Stats", "Binary"] {
        assert!(!skipped(named(&report, name)), "{name}");
    }
}

#[tokio::test]
async fn ac15_c_run_mode_runs_scripts() {
    let s = shop().await;
    let _copy = s.open_copy().await;
    let report = s
        .report(item(s.ids.shop), in_mode(UntrustedScripts::Run))
        .await;
    let get = named(&report, "Get customer");
    assert!(
        get.tests.iter().any(|t| t.name == "status 200"),
        "{:?}",
        get.tests
    );
}

#[tokio::test]
async fn ac15_d_ask_without_scripts_runs() {
    let s = shop().await;
    let _copy = s.open_copy().await;
    let report = s
        .report(item(s.ids.slow_collection), in_mode(UntrustedScripts::Ask))
        .await;
    assert_eq!(all_items(&report).len(), 2);
}
