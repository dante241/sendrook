//! `Engine::run_monitor`, `record_load_run`, `run_history_*` and `target_label`
//! (AC-06.a–h).

use sendrook_model::{
    Diagnostic, Id, Monitor, RunKind, RunQuery, RunRecordOutcome, RunRecordReport, RunSource,
    RunTarget,
};
use sendrook_monitor::MonitorEngine;

use super::support::*;

fn by_monitor(m: &Monitor) -> RunQuery {
    RunQuery {
        monitor_id: Some(m.id),
        kind: None,
        limit: 0,
    }
}

fn error_code(e: &Option<Diagnostic>) -> Option<&str> {
    e.as_ref().map(|d| d.code.as_str())
}

#[tokio::test]
async fn ac06_a_nightly_passes_and_is_recorded() {
    let ops = ops_fx().await;
    let nightly = ops.nightly();
    let run = ops.engine.run_monitor(&nightly, t(2, 0)).await.unwrap();
    assert!(!run.failed);
    assert_eq!(run.streak, 0);
    assert!(run.recorded);
    let s = &run.summary;
    assert_eq!(
        (s.kind, s.source),
        (RunKind::Collection, RunSource::Monitor)
    );
    assert_eq!(s.monitor_id, Some(nightly.id));
    assert_eq!(s.workspace_id, ops.ws_id);
    assert_eq!(s.target_name, "Team API");
    assert_eq!(s.environment_name.as_deref(), Some("Staging"));
    assert_eq!(s.outcome, RunRecordOutcome::Passed);
    assert_eq!((s.passed, s.failed, s.errors), (1, 0, 0));
    assert_eq!(ops.server.count_path("/ok"), 2);
}

#[tokio::test]
async fn ac06_b_streak_counts_failures_in_a_row() {
    let ops = ops_fx().await;
    let mut health = ops.health();
    let mut streaks = vec![];
    for n in 0..3 {
        let run = ops.engine.run_monitor(&health, t(23, n)).await.unwrap();
        assert!(run.failed);
        assert_eq!(run.summary.outcome, RunRecordOutcome::Failed);
        streaks.push(run.streak);
    }
    assert_eq!(streaks, [1, 2, 3]);
    health.target = RunTarget::Item(ops.ids.health);
    let passed = ops.engine.run_monitor(&health, t(23, 5)).await.unwrap();
    assert!(!passed.failed);
    assert_eq!(passed.streak, 0);
    health.target = RunTarget::Item(ops.ids.me);
    let again = ops.engine.run_monitor(&health, t(23, 6)).await.unwrap();
    assert_eq!((again.failed, again.streak), (true, 1));
    assert_eq!(again.cause, "500");
}

#[tokio::test]
async fn ac06_c_history_lists_and_reads_monitor_runs() {
    let ops = ops_fx().await;
    let health = ops.health();
    let mut ran = vec![];
    for n in 0..3 {
        ran.push(
            ops.engine
                .run_monitor(&health, t(23, n))
                .await
                .unwrap()
                .summary,
        );
    }
    let list = ops
        .engine
        .run_history_list(by_monitor(&health))
        .await
        .unwrap();
    ran.reverse();
    assert_eq!(list, ran);
    let record = ops.engine.run_history_get(list[0].id).await.unwrap();
    assert_eq!(record.summary, list[0]);
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("collection report expected: {:?}", record.report);
    };
    let me = report
        .iterations
        .iter()
        .flat_map(|i| &i.items)
        .find(|i| i.name == "Me")
        .expect("item Me");
    assert_eq!(me.status, Some(500));
    assert!(me.tests.iter().any(|t| !t.passed), "{:?}", me.tests);
}

#[tokio::test]
async fn ac06_d_load_runs_are_recorded_with_their_outcome() {
    let ops = ops_fx().await;
    let cases = [
        (spike(), RunRecordOutcome::Passed),
        (
            {
                let mut r = spike();
                r.cancelled = true;
                r
            },
            RunRecordOutcome::Cancelled,
        ),
        (
            {
                let mut r = spike();
                r.error = Some(Diagnostic {
                    code: "http.timeout".into(),
                    args: Default::default(),
                    message: "m".into(),
                });
                r
            },
            RunRecordOutcome::Error,
        ),
    ];
    for (report, outcome) in cases {
        let s = ops
            .engine
            .record_load_run(&report)
            .await
            .unwrap()
            .expect("recorded with a data dir");
        assert_eq!(
            (s.kind, s.source, s.monitor_id),
            (RunKind::Load, RunSource::Load, None)
        );
        assert_eq!(s.outcome, outcome);
        let got = ops.engine.run_history_get(s.id).await.unwrap();
        assert_eq!(got.report, Some(RunRecordReport::Load(report)));
    }
}

#[tokio::test]
async fn ac06_e_untrusted_copy_and_prompt_are_recorded_errors() {
    let ops = ops_fx().await;
    let (_dir, copy, engine) = ops.untrusted_copy().await;
    let mut m = ops.nightly();
    m.root = copy.to_string_lossy().into_owned();
    let run = engine.run_monitor(&m, t(2, 0)).await.unwrap();
    assert_eq!(ops.server.count(), 0);
    assert!(run.failed && run.recorded);
    assert_eq!(run.summary.outcome, RunRecordOutcome::Error);
    assert_eq!(run.cause, "workspace.trust_required");
    let record = engine.run_history_get(run.summary.id).await.unwrap();
    assert_eq!(error_code(&record.error), Some("workspace.trust_required"));

    let mut prompted = ops.nightly();
    prompted.target = RunTarget::Item(ops.ids.prompts);
    let run = ops.engine.run_monitor(&prompted, t(2, 1)).await.unwrap();
    assert_eq!(run.summary.outcome, RunRecordOutcome::Error);
    let record = ops.engine.run_history_get(run.summary.id).await.unwrap();
    assert_eq!(error_code(&record.error), Some("template.prompt_required"));
    let fine = ops
        .engine
        .run_monitor(&ops.nightly(), t(2, 2))
        .await
        .unwrap();
    assert_eq!(fine.summary.outcome, RunRecordOutcome::Passed);
}

#[tokio::test]
async fn ac06_f_secret_is_masked_in_the_record() {
    let ops = ops_fx().await;
    let mut m = ops.health();
    m.target = RunTarget::Item(ops.ids.secret_ping);
    m.environment = Some("Vault".into());
    let run = ops.engine.run_monitor(&m, t(23, 0)).await.unwrap();
    let record = ops.engine.run_history_get(run.summary.id).await.unwrap();
    let report_json = serde_json::to_string(&record.report).unwrap();
    assert!(report_json.contains("***"), "{report_json}");
    assert!(!report_json.contains(VAULT_SECRET), "{report_json}");
    let hit = ops.server.last();
    assert!(hit.query().contains(VAULT_SECRET), "{}", hit.target);
}

#[tokio::test]
async fn ac06_g_without_data_dir_runs_but_records_nothing() {
    let ops = ops_fx().await;
    let (_settings, engine) = engine_without_data(&ops).await;
    let run = engine.run_monitor(&ops.nightly(), t(2, 0)).await.unwrap();
    assert!(!run.recorded);
    assert!(ops.server.count() > 0);
    assert!(
        engine
            .run_history_list(by_monitor(&ops.nightly()))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(engine.record_load_run(&spike()).await.unwrap(), None);
}

#[tokio::test]
async fn ac06_h_target_label_joins_names() {
    let ops = ops_fx().await;
    let label = |t| ops.engine.target_label(&t);
    assert_eq!(label(RunTarget::Item(ops.ids.me)).unwrap(), "Auth › Me");
    assert_eq!(
        label(RunTarget::Item(ops.ids.orders)).unwrap(),
        "Team API › Orders"
    );
    assert_eq!(label(RunTarget::Item(ops.ids.team)).unwrap(), "Team API");
    assert_eq!(label(RunTarget::Workspace).unwrap(), "ops-api");
    let unknown = label(RunTarget::Item(Id::new())).expect_err("unknown id");
    assert_eq!(unknown.code(), "run.not_a_target");
    let run = ops
        .engine
        .run_monitor(&ops.health(), t(23, 0))
        .await
        .unwrap();
    assert_eq!(run.summary.target_name, "Auth › Me");
}
