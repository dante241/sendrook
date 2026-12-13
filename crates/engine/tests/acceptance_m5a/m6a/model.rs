//! Serde shape of the load types and `ReportKind::Html` (AC-01.a–c).

use sendrook_model::{
    AxisTick, ChartAxis, Diagnostic, ErrorCount, LoadBucket, LoadConfig, LoadEvent, LoadPlan,
    LoadThresholdKind, LoadThresholds, ReportKind, ThresholdResult,
};
use serde_json::{Value, json};

use super::support::*;

/// JSON of a value after asserting it reads back equal.
macro_rules! round_trip {
    ($value:expr) => {{
        let value = $value;
        let v = serde_json::to_value(&value).unwrap();
        let back = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(value, back, "{v}");
        v
    }};
}

fn bucket() -> LoadBucket {
    LoadBucket {
        at_ms: 1000,
        width_ms: 1000,
        requests: 5,
        errors: 1,
        dropped: 2,
        vus: 3,
        p50_us: 10,
        p95_us: 20,
        p99_us: 30,
        status_2xx: 3,
        status_3xx: 0,
        status_4xx: 1,
        status_5xx: 1,
    }
}

#[test]
fn ac01_a_report_kind_html_is_html() {
    for (kind, text) in [
        (ReportKind::Html, "html"),
        (ReportKind::Junit, "junit"),
        (ReportKind::Json, "json"),
    ] {
        assert_eq!(round_trip!(kind), json!(text));
    }
}

#[test]
fn ac01_b_load_event_is_tagged_by_kind() {
    let started = LoadEvent::Started {
        requests: 2,
        warnings: vec![],
    };
    assert_eq!(
        round_trip!(started),
        json!({"kind": "started", "requests": 2, "warnings": []})
    );
    let tick = round_trip!(LoadEvent::Tick(bucket()));
    assert_eq!(tick["kind"], "tick");
    assert_eq!(tick["at_ms"], 1000);
    assert_eq!(tick["status_5xx"], 1);
    let done = round_trip!(LoadEvent::Completed {
        totals: spike().totals,
        cancelled: true,
    });
    assert_eq!(done["kind"], "completed");
    assert_eq!(done["cancelled"], true);
    assert_eq!(done["totals"]["requests"], 23_950);
}

#[test]
fn ac01_c_load_types_round_trip() {
    let cfg = LoadConfig {
        rps: None,
        ..spike().config
    };
    assert_eq!(round_trip!(cfg)["rps"], Value::Null);
    round_trip!(spike().config);
    round_trip!(LoadThresholds {
        max_error_rate_pct: Some(1.5),
        max_p95_ms: Some(250),
    });
    round_trip!(spike());
    round_trip!(empty());
    let spike = spike();
    round_trip!(LoadPlan {
        target: spike.target.clone(),
        requests: spike.requests.clone(),
        warnings: vec![Diagnostic::new("load.scripts_skipped", "skipped")],
    });
    for (kind, text) in [
        (LoadThresholdKind::ErrorRate, "error_rate"),
        (LoadThresholdKind::P95, "p95"),
    ] {
        let v = round_trip!(ThresholdResult {
            kind,
            limit: 1.0,
            actual: 0.5,
            passed: true,
        });
        assert_eq!(v["kind"], text);
    }
    round_trip!(ChartAxis {
        y_max: 200.0,
        y_ticks: vec![0.0, 50.0, 100.0, 150.0, 200.0],
        x_ticks: vec![AxisTick {
            at_ms: 30_000,
            label: "0:30".into(),
        }],
    });
    round_trip!(ErrorCount {
        code: "http.connect".into(),
        count: 40,
    });
}
