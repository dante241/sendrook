//! Serde shape of the new model types (AC-01.a–c); the bindings side (AC-01.d) is in
//! `sendrook-app` `m6b::`.

use sendrook_model::{
    ErrorInfo, Id, LoadProgress, LoadTestOpen, LoadTestSection, MonitorFailed, MonitorRan,
    MonitorStatus, ReportFile, RunKind, RunQuery, RunRecord, RunRecordOutcome, RunRecordReport,
    RunRecordSummary, RunSource, RunTarget, Schedule, UserSettings,
};
use serde_json::{Value, json};

use super::support::*;

fn same_type<T>(_: &T, _: &T) {}

/// Serializes `value`, reads it back as the same type and asserts equality.
macro_rules! round_trip {
    ($value:expr) => {{
        let value = $value;
        let text = serde_json::to_string(&value).unwrap();
        let back = serde_json::from_str(&text).unwrap();
        same_type(&value, &back);
        assert_eq!(back, value, "{text}");
    }};
}

fn summary(ws: Id, monitor: Option<Id>) -> RunRecordSummary {
    RunRecordSummary {
        id: Id::new(),
        workspace_id: ws,
        kind: RunKind::Collection,
        source: RunSource::Monitor,
        monitor_id: monitor,
        target_name: "Auth › Me".into(),
        environment_name: Some("Production".into()),
        started_unix_ms: t(23, 0),
        duration_us: 12_000,
        outcome: RunRecordOutcome::Failed,
        passed: 0,
        failed: 1,
        errors: 0,
    }
}

fn failed_info() -> ErrorInfo {
    ErrorInfo {
        code: "monitor.failed".into(),
        message: "m".into(),
        detail: [
            ("target", "Auth › Me"),
            ("environment", "Production"),
            ("cause", "500"),
            ("streak", "3"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    }
}

#[test]
fn ac01_a_schedule_is_tagged_by_kind() {
    let interval = Schedule::Interval { minutes: 15 };
    let cron = Schedule::Cron {
        expr: "0 2 * * *".into(),
    };
    assert_eq!(
        serde_json::to_value(&interval).unwrap(),
        json!({"kind": "interval", "minutes": 15})
    );
    assert_eq!(
        serde_json::to_value(&cron).unwrap(),
        json!({"kind": "cron", "expr": "0 2 * * *"})
    );
    let parsed: Schedule = serde_json::from_value(json!({"kind": "cron", "expr": "0 2 * * *"}))
        .expect("cron schedule");
    assert_eq!(parsed, cron);
    round_trip!(interval);
    round_trip!(cron);
}

#[tokio::test]
async fn ac01_b_new_types_round_trip_and_enums_are_snake_case() {
    let ops = ops_fx().await;
    let health = ops.health();
    round_trip!(health.clone());
    round_trip!(ops.nightly());
    round_trip!(ops.spike());
    round_trip!(ops.spike().spec);
    let last = summary(ops.ws_id, Some(health.id));
    round_trip!(MonitorStatus {
        monitor: health.clone(),
        target_label: "Auth › Me".into(),
        last: Some(last.clone()),
        next_unix_ms: Some(t(23, 30)),
    });
    round_trip!(last.clone());
    round_trip!(RunRecord {
        summary: last.clone(),
        report: Some(RunRecordReport::Load(spike())),
        error: None,
    });
    round_trip!(RunQuery {
        monitor_id: Some(health.id),
        kind: Some(RunKind::Load),
        limit: 0,
    });
    round_trip!(LoadTestOpen {
        target: Some(RunTarget::Item(ops.ids.orders)),
        section: LoadTestSection::Monitors,
        monitor_id: Some(health.id),
        run_id: Some(last.id),
    });
    round_trip!(MonitorFailed {
        monitor_id: health.id,
        run_id: last.id,
        name: "Health check".into(),
        error: failed_info(),
    });
    round_trip!(MonitorRan {
        monitor_id: health.id,
        run: last.clone(),
    });
    round_trip!(LoadProgress::Completed(spike()));
    round_trip!(LoadProgress::Failed(failed_info()));
    round_trip!(ReportFile {
        name: "run-2026-12-08.html".into(),
        modified_unix_ms: t(9, 0),
        size: 1024,
    });

    let s = |v: Value| v.as_str().unwrap().to_owned();
    assert_eq!(s(json!(RunKind::Collection)), "collection");
    assert_eq!(s(json!(RunKind::Load)), "load");
    assert_eq!(s(json!(RunSource::Monitor)), "monitor");
    assert_eq!(s(json!(RunSource::Runner)), "runner");
    assert_eq!(s(json!(RunRecordOutcome::Cancelled)), "cancelled");
    assert_eq!(s(json!(RunRecordOutcome::Passed)), "passed");
    assert_eq!(s(json!(LoadTestSection::Monitors)), "monitors");
    assert_eq!(s(json!(LoadTestSection::Load)), "load");
}

#[test]
fn ac01_c_user_settings_without_the_two_keys() {
    let old: UserSettings = serde_json::from_str(r#"{"theme":"system"}"#).unwrap();
    assert!(old.load_tests.is_empty());
    assert!(old.monitors.is_empty());
    let written = serde_json::to_value(UserSettings::default()).unwrap();
    assert!(written.get("load_tests").is_none(), "{written}");
    assert!(written.get("monitors").is_none(), "{written}");
}
