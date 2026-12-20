//! Model contract for request history: history limits in user settings (defaults, range
//! check, unknown keys kept), the data folder settings, and the JSON shape of history DTOs.
//!
//! The TypeScript side of these types (`specta` derive) is checked by the bindings drift test
//! of the app (`cargo test -p sendrook-app --test it bindings::`), since this crate's tests build
//! without the `specta` feature.

use sendrook_model::{
    Extra, HistoryBody, HistoryClearScope, HistoryLimitError, HistoryOutcome, HistorySettings,
    PendingDataDir, UserSettings,
};
use serde_json::json;

fn limit_error(settings: &HistorySettings) -> HistoryLimitError {
    settings
        .validate()
        .expect_err("out-of-range value must be rejected")
}

fn assert_limit(err: &HistoryLimitError, field: &str, min: u64, max: u64) {
    assert_eq!(err.field, field);
    assert_eq!(err.min, min, "min of {field}");
    assert_eq!(err.max, max, "max of {field}");
}

// ---- history limits ----

#[test]
fn history_settings_default_is_30_days_5000_entries_1mib_10_per_request() {
    let d = HistorySettings::default();
    assert_eq!(d.max_days, 30);
    assert_eq!(d.max_entries, 5000);
    assert_eq!(d.max_body_bytes, 1_048_576);
    assert_eq!(d.per_request, 10);
    assert!(d.extra.is_empty());
    assert!(d.validate().is_ok());
}

#[test]
fn ac06_e_range_bounds_are_accepted() {
    let low = HistorySettings {
        max_days: 1,
        max_entries: 1,
        max_body_bytes: 1024,
        per_request: 2,
        extra: Extra::new(),
    };
    assert!(low.validate().is_ok());
    let high = HistorySettings {
        max_days: 365,
        max_entries: 50_000,
        max_body_bytes: 10_485_760,
        per_request: 50,
        extra: Extra::new(),
    };
    assert!(high.validate().is_ok());
}

#[test]
fn ac06_e_max_days_zero_is_rejected_with_field_min_max() {
    let s = HistorySettings {
        max_days: 0,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_days", 1, 365);
    let s = HistorySettings {
        max_days: 366,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_days", 1, 365);
}

#[test]
fn ac06_e_per_request_one_is_rejected_with_field_min_max() {
    let s = HistorySettings {
        per_request: 1,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "per_request", 2, 50);
    let s = HistorySettings {
        per_request: 51,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "per_request", 2, 50);
}

#[test]
fn ac06_e_max_entries_50001_is_rejected_with_field_min_max() {
    let s = HistorySettings {
        max_entries: 50_001,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_entries", 1, 50_000);
    let s = HistorySettings {
        max_entries: 0,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_entries", 1, 50_000);
}

#[test]
fn ac06_e_max_body_bytes_512_is_rejected_with_field_min_max() {
    let s = HistorySettings {
        max_body_bytes: 512,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_body_bytes", 1024, 10_485_760);
    let s = HistorySettings {
        max_body_bytes: 10_485_761,
        ..HistorySettings::default()
    };
    assert_limit(&limit_error(&s), "max_body_bytes", 1024, 10_485_760);
}

#[test]
fn ac06_e_first_wrong_field_is_reported_in_fixed_order() {
    let all_wrong = HistorySettings {
        max_days: 0,
        max_entries: 0,
        max_body_bytes: 0,
        per_request: 0,
        extra: Extra::new(),
    };
    assert_eq!(limit_error(&all_wrong).field, "max_days");
    let s = HistorySettings {
        max_days: 30,
        ..all_wrong.clone()
    };
    assert_eq!(limit_error(&s).field, "max_entries");
    let s = HistorySettings {
        max_entries: 5000,
        ..s
    };
    assert_eq!(limit_error(&s).field, "max_body_bytes");
    let s = HistorySettings {
        max_body_bytes: 1_048_576,
        ..s
    };
    assert_eq!(limit_error(&s).field, "per_request");
}

#[test]
fn ac06_e_limit_error_code_is_settings_invalid_history_limit() {
    let s = HistorySettings {
        max_days: 0,
        ..HistorySettings::default()
    };
    assert_eq!(limit_error(&s).code(), "settings.invalid_history_limit");
}

// ---- settings.json round-trip ----

#[test]
fn old_settings_without_history_or_data_dir_read_as_defaults() {
    let settings: UserSettings = serde_json::from_value(json!({ "theme": "Dark" })).unwrap();
    assert_eq!(settings.history, HistorySettings::default());
    assert_eq!(settings.data_dir, None);
    assert_eq!(settings.pending_data_dir, None);
    assert!(settings.extra.is_empty(), "nothing lands in extra");

    let written = serde_json::to_value(&settings).unwrap();
    let obj = written.as_object().unwrap();
    assert!(!obj.contains_key("data_dir"), "json: {written}");
    assert!(!obj.contains_key("pending_data_dir"), "json: {written}");
}

#[test]
fn unknown_history_key_survives_read_and_write() {
    let settings: UserSettings =
        serde_json::from_value(json!({ "history": { "max_days": 7, "future_knob": 1 } })).unwrap();
    assert_eq!(settings.history.max_days, 7);
    assert_eq!(settings.history.max_entries, 5000);
    assert_eq!(settings.history.max_body_bytes, 1_048_576);
    assert_eq!(settings.history.per_request, 10);
    assert_eq!(settings.history.extra.get("future_knob"), Some(&json!(1)));
    assert!(settings.extra.is_empty(), "the key stays inside history");

    let written = serde_json::to_value(&settings).unwrap();
    assert_eq!(written["history"]["future_knob"], json!(1));
    assert_eq!(written["history"]["max_days"], json!(7));
    let again: UserSettings = serde_json::from_value(written).unwrap();
    assert_eq!(again, settings);
}

#[test]
fn data_dir_and_pending_data_dir_round_trip_when_set() {
    let settings = UserSettings {
        data_dir: Some("/Users/me/Sendrook".to_string()),
        pending_data_dir: Some(PendingDataDir { target: None }),
        ..UserSettings::default()
    };
    let written = serde_json::to_value(&settings).unwrap();
    assert_eq!(written["data_dir"], json!("/Users/me/Sendrook"));
    assert!(written.get("pending_data_dir").is_some(), "json: {written}");
    let back: UserSettings = serde_json::from_value(written).unwrap();
    assert_eq!(back, settings);

    let moving = UserSettings {
        pending_data_dir: Some(PendingDataDir {
            target: Some("/Volumes/Data/Sendrook".to_string()),
        }),
        ..UserSettings::default()
    };
    let back: UserSettings =
        serde_json::from_value(serde_json::to_value(&moving).unwrap()).unwrap();
    assert_eq!(back, moving);
}

// ---- JSON shape of history DTOs ----

#[test]
fn history_outcome_is_snake_case() {
    assert_eq!(
        serde_json::to_value(HistoryOutcome::Completed).unwrap(),
        json!("completed")
    );
    assert_eq!(
        serde_json::to_value(HistoryOutcome::Failed).unwrap(),
        json!("failed")
    );
}

#[test]
fn history_body_is_tagged_by_snake_case_type() {
    assert_eq!(
        serde_json::to_value(HistoryBody::None).unwrap()["type"],
        json!("none")
    );
    let text = HistoryBody::Text {
        text: "{}".to_string(),
        truncated: false,
    };
    let value = serde_json::to_value(&text).unwrap();
    assert_eq!(value["type"], json!("text"));
    assert_eq!(value["text"], json!("{}"));
    assert_eq!(value["truncated"], json!(false));
    let back: HistoryBody = serde_json::from_value(value).unwrap();
    assert_eq!(back, text);

    let form = HistoryBody::Form {
        fields: vec![("a".to_string(), "1".to_string())],
    };
    assert_eq!(serde_json::to_value(&form).unwrap()["type"], json!("form"));
    let multipart = HistoryBody::Multipart { parts: Vec::new() };
    assert_eq!(
        serde_json::to_value(&multipart).unwrap()["type"],
        json!("multipart")
    );
}

#[test]
fn history_clear_scope_is_tagged_by_scope() {
    assert_eq!(
        serde_json::to_value(HistoryClearScope::Workspace).unwrap(),
        json!({ "scope": "workspace" })
    );
    assert_eq!(
        serde_json::to_value(HistoryClearScope::All).unwrap(),
        json!({ "scope": "all" })
    );
    let back: HistoryClearScope = serde_json::from_value(json!({ "scope": "all" })).unwrap();
    assert_eq!(back, HistoryClearScope::All);
}

// ---- saved load tests, monitors and run history (JSON shape) ----

mod m6b {
    // Type names, fields and serde tags come from the shared contract of the phase.
    //! Clause map:
    //! - AC-01.a: `Schedule` is tagged by `kind` in snake_case and round-trips
    //! - AC-01.b: the new DTOs round-trip with the `health`/`spike` fixture values; the new
    //!   enums serialize to snake_case strings
    //! - AC-01.c: `UserSettings` without `load_tests`/`monitors` reads two empty lists, and
    //!   the default does not write the two keys

    use std::collections::BTreeMap;
    use std::fmt::Debug;

    use sendrook_model::{
        AxisTick, ChartAxis, Diagnostic, ErrorInfo, Id, LoadBucket, LoadEvent, LoadProgress,
        LoadSpec, LoadTestOpen, LoadTestSection, Monitor, MonitorFailed, MonitorRan, MonitorStatus,
        ReportFile, RunKind, RunQuery, RunRecord, RunRecordOutcome, RunRecordSummary, RunSource,
        RunTarget, SavedLoadTest, Schedule, UserSettings,
    };
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::json;

    fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) {
        let json = serde_json::to_value(value).unwrap();
        let back: T = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(&back, value, "json: {json}");
    }

    fn health() -> Monitor {
        Monitor {
            id: Id::new(),
            workspace_id: Id::new(),
            root: "/work/team".to_string(),
            name: "Health check".to_string(),
            target: RunTarget::Item(Id::new()),
            target_path: "auth/me.req.yaml".to_string(),
            environment: Some("Production".to_string()),
            schedule: Schedule::Interval { minutes: 15 },
            notify: true,
            enabled: true,
            mute_until_ms: None,
        }
    }

    fn spike() -> SavedLoadTest {
        SavedLoadTest {
            id: Id::new(),
            workspace_id: Id::new(),
            root: "/work/team".to_string(),
            name: "Checkout spike".to_string(),
            target: RunTarget::Item(Id::new()),
            target_path: "team-api/orders".to_string(),
            spec: LoadSpec {
                vus: "50".to_string(),
                rps: "200".to_string(),
                duration: "2m".to_string(),
                ramp_up: "30s".to_string(),
                environment: Some("Staging".to_string()),
            },
        }
    }

    fn summary(m: &Monitor) -> RunRecordSummary {
        RunRecordSummary {
            id: Id::new(),
            workspace_id: m.workspace_id,
            kind: RunKind::Collection,
            source: RunSource::Monitor,
            monitor_id: Some(m.id),
            target_name: "Auth › Me".to_string(),
            environment_name: m.environment.clone(),
            started_unix_ms: 1_765_000_000_000,
            duration_us: 42_000,
            outcome: RunRecordOutcome::Failed,
            passed: 0,
            failed: 1,
            errors: 0,
        }
    }

    fn monitor_failed_error() -> ErrorInfo {
        let detail = [
            ("target", "Auth › Me"),
            ("environment", "Production"),
            ("cause", "500"),
            ("streak", "3"),
        ];
        ErrorInfo {
            code: "monitor.failed".to_string(),
            message: "monitor failed".to_string(),
            detail: detail
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    #[test]
    fn ac01_a_schedule_is_tagged_by_kind() {
        let cases = [
            (
                Schedule::Interval { minutes: 15 },
                json!({ "kind": "interval", "minutes": 15 }),
            ),
            (
                Schedule::Cron {
                    expr: "0 2 * * *".to_string(),
                },
                json!({ "kind": "cron", "expr": "0 2 * * *" }),
            ),
        ];
        for (schedule, expected) in cases {
            assert_eq!(serde_json::to_value(&schedule).unwrap(), expected);
            let back: Schedule = serde_json::from_value(expected).unwrap();
            assert_eq!(back, schedule);
        }
    }

    #[test]
    fn ac01_b_new_dtos_round_trip_with_fixture_values() {
        let health = health();
        let spike = spike();
        let last = summary(&health);
        round_trip(&health);
        round_trip(&spike);
        round_trip(&spike.spec);
        round_trip(&last);
        round_trip(&MonitorStatus {
            monitor: health.clone(),
            target_label: "Auth › Me".to_string(),
            last: Some(last.clone()),
            next_unix_ms: Some(1_765_000_900_000),
        });
        round_trip(&RunRecord {
            summary: last.clone(),
            report: None,
            error: Some(Diagnostic::new("http.connect", "connection refused")),
        });
        round_trip(&RunQuery {
            monitor_id: Some(health.id),
            kind: Some(RunKind::Collection),
            limit: 50,
        });
        round_trip(&LoadTestOpen {
            target: Some(spike.target),
            section: LoadTestSection::Monitors,
            monitor_id: Some(health.id),
            run_id: Some(last.id),
        });
        round_trip(&MonitorFailed {
            monitor_id: health.id,
            run_id: last.id,
            name: health.name.clone(),
            error: monitor_failed_error(),
        });
        round_trip(&MonitorRan {
            monitor_id: health.id,
            run: last,
        });
        round_trip(&LoadProgress::Event {
            event: LoadEvent::Tick(LoadBucket::default()),
            axis: ChartAxis {
                y_max: 1000.0,
                y_ticks: vec![0.0, 500.0, 1000.0],
                x_ticks: vec![AxisTick {
                    at_ms: 0,
                    label: "0:00".to_string(),
                }],
            },
        });
        round_trip(&LoadProgress::Failed(monitor_failed_error()));
        round_trip(&ReportFile {
            name: "checkout-spike.json".to_string(),
            modified_unix_ms: 1_765_000_000_000,
            size: 2048,
        });
    }

    #[test]
    fn ac01_b_new_enums_are_snake_case() {
        let cases = [
            (serde_json::to_value(RunKind::Collection), "collection"),
            (serde_json::to_value(RunKind::Load), "load"),
            (serde_json::to_value(RunSource::Runner), "runner"),
            (serde_json::to_value(RunSource::Monitor), "monitor"),
            (serde_json::to_value(RunSource::Load), "load"),
            (serde_json::to_value(RunRecordOutcome::Passed), "passed"),
            (serde_json::to_value(RunRecordOutcome::Failed), "failed"),
            (serde_json::to_value(RunRecordOutcome::Error), "error"),
            (
                serde_json::to_value(RunRecordOutcome::Cancelled),
                "cancelled",
            ),
            (serde_json::to_value(LoadTestSection::Load), "load"),
            (serde_json::to_value(LoadTestSection::Monitors), "monitors"),
        ];
        for (value, expected) in cases {
            assert_eq!(value.unwrap(), json!(expected));
        }
    }

    #[test]
    fn ac01_c_settings_without_the_two_lists_read_empty_and_default_omits_them() {
        let settings: UserSettings = serde_json::from_value(json!({ "theme": "Dark" })).unwrap();
        assert!(settings.load_tests.is_empty());
        assert!(settings.monitors.is_empty());
        assert!(settings.extra.is_empty(), "nothing lands in extra");

        let written = serde_json::to_value(UserSettings::default()).unwrap();
        let obj = written.as_object().unwrap();
        assert!(!obj.contains_key("load_tests"), "json: {written}");
        assert!(!obj.contains_key("monitors"), "json: {written}");

        let filled = UserSettings {
            load_tests: vec![spike()],
            monitors: vec![health()],
            ..UserSettings::default()
        };
        let written = serde_json::to_value(&filled).unwrap();
        assert_eq!(written["monitors"][0]["name"], json!("Health check"));
        assert_eq!(written["load_tests"][0]["name"], json!("Checkout spike"));
        let back: UserSettings = serde_json::from_value(written).unwrap();
        assert_eq!(back, filled);
    }
}
