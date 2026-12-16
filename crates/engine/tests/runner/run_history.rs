//! Run history: recording collection and load runs and listing or opening them through the engine.
//!
//! Clause map:
//! - AC-06.c: runs of one monitor, newest first; `get` returns the collection report
//!   (`Me` status 500, its test failed); an unknown id → `run_history.not_found {id}`
//! - AC-06.d: `record_load_run` → kind and source `load`, outcome from `cancelled` and
//!   `error`, counts from the checks; `get` returns the load report
//! - AC-06.g: without a data dir a monitor still runs, nothing is recorded
//! - `record_monitor_failure`: a run that could not start is recorded with its error
//! - `get` of a run another workspace recorded → `run_history.not_found {id}`

use sendrook_engine::Engine;
use sendrook_model::{
    Diagnostic, Id, LoadReport, RunKind, RunQuery, RunRecordOutcome, RunRecordReport, RunSource,
    WorkspaceTemplate,
};
use sendrook_monitor::MonitorEngine;

use crate::support::ops::*;
use crate::support::reports::spike;

#[tokio::test]
async fn ac06_c_lists_runs_of_a_monitor_newest_first_and_opens_one() {
    let o = ops().await;
    let t0 = now_ms();
    let mut ids = vec![];
    for k in 0..3 {
        let run = o.engine.run_monitor(&o.health, t0 + k * MINUTE_MS).await;
        ids.push(run.unwrap().summary.id);
    }
    let nightly = o.engine.run_monitor(&o.nightly, t0 + 3 * MINUTE_MS).await;
    let nightly = nightly.unwrap().summary.id;
    let listed = o.engine.run_history_list(query(Some(o.health.id))).await;
    let listed: Vec<Id> = listed.unwrap().iter().map(|s| s.id).collect();
    assert_eq!(listed, [ids[2], ids[1], ids[0]]);
    let all = o.engine.run_history_list(query(None)).await.unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].id, nightly);

    let record = o.engine.run_history_get(ids[2]).await.unwrap();
    assert_eq!(record.summary.id, ids[2]);
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("not a collection report: {:?}", record.report);
    };
    let me = (report.iterations.iter())
        .flat_map(|i| &i.items)
        .find(|i| i.name == "Me")
        .expect("no item Me");
    assert_eq!(me.status, Some(500));
    assert!(me.tests.iter().any(|t| !t.passed), "{:?}", me.tests);

    let unknown = Id::new();
    let e = o.engine.run_history_get(unknown).await.unwrap_err();
    assert_eq!(e.code(), "run_history.not_found");
    assert_eq!(e.args().get("id"), Some(&unknown.to_string()));
}

#[tokio::test]
async fn ac06_d_records_load_runs_with_their_outcome() {
    let o = ops().await;
    let passed = spike();
    let cancelled = LoadReport {
        cancelled: true,
        ..spike()
    };
    let failed = LoadReport {
        error: Some(Diagnostic::new("http.connect", "connection refused")),
        ..spike()
    };
    let cases = [
        (passed, RunRecordOutcome::Passed),
        (cancelled, RunRecordOutcome::Cancelled),
        (failed, RunRecordOutcome::Error),
    ];
    for (report, outcome) in cases {
        let s = o.engine.record_load_run(&report).await.unwrap();
        let s = s.expect("not recorded");
        assert_eq!(
            (s.kind, s.source, s.monitor_id, s.outcome),
            (RunKind::Load, RunSource::Load, None, outcome)
        );
        assert_eq!(
            (s.passed, s.failed, s.errors),
            (
                report.totals.checks_passed,
                report.totals.checks_failed,
                report.totals.errors
            )
        );
        let record = o.engine.run_history_get(s.id).await.unwrap();
        assert_eq!(record.summary, s);
        assert_eq!(record.report, Some(RunRecordReport::Load(report)));
    }
    let loads = RunQuery {
        kind: Some(RunKind::Load),
        ..query(None)
    };
    assert_eq!(o.engine.run_history_list(loads).await.unwrap().len(), 3);
}

#[tokio::test]
async fn ac06_g_without_a_data_dir_runs_but_records_nothing() {
    let o = ops().await;
    let engine = o.engine_without_data().await;
    let run = engine.run_monitor(&o.nightly, now_ms()).await.unwrap();
    assert!(!run.recorded);
    assert!(!run.failed);
    assert_eq!(o.server.count_path("/ok"), 2);
    assert_eq!(engine.run_history_list(query(None)).await.unwrap(), vec![]);
    assert_eq!(engine.record_load_run(&spike()).await.unwrap(), None);
}

#[tokio::test]
async fn record_monitor_failure_records_the_error_and_counts_the_streak() {
    let o = ops().await;
    let t0 = now_ms();
    let error = Diagnostic::new("history.too_new", "history is too new");
    let first = o
        .engine
        .record_monitor_failure(&o.health, error.clone(), t0);
    let first = first.await.unwrap();
    assert!(first.recorded && first.failed);
    assert_eq!((first.streak, first.cause.as_str()), (1, "history.too_new"));
    assert_eq!(first.summary.outcome, RunRecordOutcome::Error);
    assert_eq!(first.summary.monitor_id, Some(o.health.id));
    let record = o.engine.run_history_get(first.summary.id).await.unwrap();
    assert_eq!((record.report, record.error), (None, Some(error.clone())));
    let next = o
        .engine
        .record_monitor_failure(&o.health, error, t0 + MINUTE_MS);
    assert_eq!(next.await.unwrap().streak, 2);
}

#[tokio::test]
async fn get_of_a_run_of_another_workspace_is_not_found() {
    let o = ops().await;
    let run = o.engine.run_monitor(&o.health, now_ms()).await.unwrap();
    let id = run.summary.id;
    let other = Engine::with_shared(o.engine.shared().clone());
    let dir = o.tmp.path().join("other");
    other
        .create_workspace(&dir, "other", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let e = other.run_history_get(id).await.unwrap_err();
    assert_eq!(e.code(), "run_history.not_found");
    assert_eq!(e.args().get("id"), Some(&id.to_string()));
    assert_eq!(o.engine.run_history_get(id).await.unwrap().summary.id, id);
}
