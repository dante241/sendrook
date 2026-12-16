//! Running a monitor once: the recorded run, the failure streak and the failure cause.
//!
//! Clause map:
//! - AC-06.a: `nightly` passes, recorded as a monitor collection run of `Team API` on `Staging`
//! - AC-06.b: `health` fails three times (streak 1, 2, 3, cause `500`); a pass resets it
//! - AC-06.e: untrusted copy → `workspace.trust_required`, nothing sent, still recorded;
//!   `Prompts` → `template.prompt_required`
//! - AC-06.f: a secret in the URL is masked in the recorded report and sent for real
//! - AC-06.h: `target_label` of items, of the workspace and of an unknown id
//! - history off: a failed run is still returned, unrecorded, streak 1
//! - only tests failed on a 2xx response: the cause is `tests_failed`

use sendrook_engine::{Engine, EngineShared};
use sendrook_model::{
    Id, Item, Monitor, RunKind, RunRecordOutcome, RunRecordReport, RunSource, RunTarget,
};
use sendrook_monitor::MonitorEngine;
use sendrook_script::Limits;

use crate::support::data_scope::{hits_on, query_of, save_workspace, team_options};
use crate::support::ops::*;

#[tokio::test]
async fn ac06_a_nightly_passes_and_is_recorded() {
    let o = ops().await;
    let run = o.engine.run_monitor(&o.nightly, now_ms()).await.unwrap();
    assert!(run.recorded);
    assert!(!run.failed);
    assert_eq!(run.streak, 0);
    let s = &run.summary;
    assert_eq!(
        (s.kind, s.source, s.monitor_id, s.workspace_id),
        (
            RunKind::Collection,
            RunSource::Monitor,
            Some(o.nightly.id),
            o.ws.id
        )
    );
    assert_eq!(
        (s.target_name.as_str(), s.environment_name.as_deref()),
        ("Team API", Some("Staging"))
    );
    assert_eq!(
        (s.outcome, s.passed, s.failed, s.errors),
        (RunRecordOutcome::Passed, 1, 0, 0)
    );
    assert_eq!(o.server.count_path("/ok"), 2);
    let listed = o.engine.run_history_list(query(Some(o.nightly.id))).await;
    assert_eq!(listed.unwrap(), vec![run.summary.clone()]);
}

#[tokio::test]
async fn ac06_b_streak_counts_failures_in_a_row_and_a_pass_resets_it() {
    let o = ops().await;
    let t0 = now_ms();
    let mut streaks = vec![];
    for k in 0..3 {
        let run = o.engine.run_monitor(&o.health, t0 + k * MINUTE_MS).await;
        let run = run.unwrap();
        assert!(run.failed && run.recorded, "{run:?}");
        assert_eq!(run.cause, "500");
        streaks.push(run.streak);
    }
    assert_eq!(streaks, [1, 2, 3]);
    let healthy = Monitor {
        target: RunTarget::Item(o.ids.health),
        target_path: "team-api/health.req.yaml".into(),
        ..o.health.clone()
    };
    let run = o.engine.run_monitor(&healthy, t0 + 3 * MINUTE_MS).await;
    let run = run.unwrap();
    assert!(!run.failed);
    assert_eq!(run.streak, 0);
    let run = o.engine.run_monitor(&o.health, t0 + 4 * MINUTE_MS).await;
    let run = run.unwrap();
    assert!(run.failed);
    assert_eq!(run.streak, 1);
}

#[tokio::test]
async fn history_off_still_returns_the_failed_run_unrecorded() {
    let o = ops().await;
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join("history.sqlite")).unwrap();
    let options = team_options(&o.store, data.path(), Limits::default());
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine.open_workspace(&o.root).await.unwrap();
    let off = engine.shared().history_error().expect("history is off");
    assert_eq!(off.code(), "history.unavailable");
    let t0 = now_ms();
    for k in 0..2 {
        let run = engine.run_monitor(&o.health, t0 + k * MINUTE_MS).await;
        let run = run.unwrap();
        assert!(run.failed && !run.recorded, "{run:?}");
        assert_eq!((run.streak, run.cause.as_str()), (1, "500"));
        assert_eq!(run.summary.outcome, RunRecordOutcome::Failed);
    }
}

#[tokio::test]
async fn only_failed_tests_on_a_2xx_response_give_the_tests_failed_cause() {
    let o = ops().await;
    let mut ws = o.ws.clone();
    let team_api = (ws.collections.iter_mut())
        .find(|c| c.id == o.ids.team_api)
        .unwrap();
    for item in &mut team_api.items {
        if let Item::Request(r) = item {
            r.assertions[0].expected = "201".into();
        }
    }
    save_workspace(&o.root, &ws);
    o.engine.open_workspace(&o.root).await.unwrap();
    let m = o.monitor(
        "Health",
        RunTarget::Item(o.ids.health),
        "team-api/health.req.yaml",
        "Production",
    );
    let run = o.engine.run_monitor(&m, now_ms()).await.unwrap();
    assert!(run.failed, "{run:?}");
    assert_eq!(run.summary.outcome, RunRecordOutcome::Failed);
    assert_eq!(
        (run.summary.failed, run.cause.as_str()),
        (1, "tests_failed")
    );
}

#[tokio::test]
async fn ac06_e_untrusted_copy_records_trust_required_without_sending() {
    let o = ops().await;
    let _copy = o.open_untrusted_copy().await;
    let run = o.engine.run_monitor(&o.nightly, now_ms()).await.unwrap();
    assert!(run.recorded && run.failed);
    assert_eq!(run.summary.outcome, RunRecordOutcome::Error);
    assert_eq!(run.cause, "workspace.trust_required");
    assert_eq!(o.server.count(), 0);
    let record = o.engine.run_history_get(run.summary.id).await.unwrap();
    assert_eq!(
        record.error.map(|d| d.code).as_deref(),
        Some("workspace.trust_required")
    );
}

#[tokio::test]
async fn ac06_e_prompted_target_records_prompt_required() {
    let o = ops().await;
    let m = o.monitor(
        "Prompts",
        RunTarget::Item(o.ids.prompts),
        "prompts",
        "Staging",
    );
    let run = o.engine.run_monitor(&m, now_ms()).await.unwrap();
    assert!(run.recorded && run.failed);
    assert_eq!(run.summary.outcome, RunRecordOutcome::Error);
    assert_eq!(run.cause, "template.prompt_required");
    let record = o.engine.run_history_get(run.summary.id).await.unwrap();
    assert_eq!(
        record.error.map(|d| d.code).as_deref(),
        Some("template.prompt_required")
    );
}

#[tokio::test]
async fn ac06_f_secret_is_masked_in_the_record_and_sent_for_real() {
    let o = ops().await;
    let m = o.monitor(
        "Vault ping",
        RunTarget::Item(o.ids.secret_ping),
        "auth/secret-ping.req.yaml",
        "Vault",
    );
    let run = o.engine.run_monitor(&m, now_ms()).await.unwrap();
    assert!(run.recorded);
    let record = o.engine.run_history_get(run.summary.id).await.unwrap();
    assert!(matches!(
        record.report,
        Some(RunRecordReport::Collection(_))
    ));
    let json = serde_json::to_string(&record).unwrap();
    assert!(json.contains("***"), "{json}");
    assert!(!json.contains(VAULT_SECRET), "{json}");
    let hit = hits_on(&o.server, "/ok").pop().expect("no /ok request");
    assert_eq!(query_of(&hit, "t").as_deref(), Some(VAULT_SECRET));
}

#[tokio::test]
async fn ac06_h_target_label_names_the_path_from_the_collection_down() {
    let o = ops().await;
    let label = |t: RunTarget| o.engine.target_label(&t);
    assert_eq!(label(RunTarget::Item(o.ids.me)).unwrap(), "Auth › Me");
    assert_eq!(
        label(RunTarget::Item(o.ids.orders)).unwrap(),
        "Team API › Orders"
    );
    assert_eq!(label(RunTarget::Item(o.ids.team_api)).unwrap(), "Team API");
    assert_eq!(label(RunTarget::Workspace).unwrap(), "ops-api");
    let unknown = label(RunTarget::Item(Id::new())).unwrap_err();
    assert_eq!(unknown.code(), "run.not_a_target");
    let run = o.engine.run_monitor(&o.health, now_ms()).await.unwrap();
    assert_eq!(run.summary.target_name, "Auth › Me");
}
