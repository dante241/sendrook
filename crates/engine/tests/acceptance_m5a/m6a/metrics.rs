//! Pure parts of a load test: duration / error-rate parsing (AC-03.a–d), metrics and
//! nearest-rank percentiles (AC-12.a–g), the chart axis (AC-13.a–c) and thresholds
//! (AC-15.a, b).

use sendrook_engine::chart;
use sendrook_load as load;
use sendrook_model::{LoadThresholdKind, LoadThresholds, LoadTotals};

use super::support::*;

fn ok_sample(latency_us: u32) -> load::Sample {
    load::Sample {
        latency_us: Some(latency_us),
        connect_us: 0,
        tls_us: 0,
        status: Some(200),
        error: None,
    }
}

fn transport(code: &str) -> load::Sample {
    load::Sample {
        latency_us: None,
        connect_us: 0,
        tls_us: 0,
        status: None,
        error: Some(code.into()),
    }
}

fn labels(axis: &sendrook_model::ChartAxis) -> Vec<&str> {
    axis.x_ticks.iter().map(|t| t.label.as_str()).collect()
}

#[test]
fn ac03_a_parse_duration_values() {
    for (text, ms) in [
        ("30s", 30_000),
        ("2m", 120_000),
        ("1m30s", 90_000),
        ("250ms", 250),
        ("45", 45_000),
        ("1h", 3_600_000),
        ("1h2m3s", 3_723_000),
    ] {
        assert_eq!(load::parse_duration(text).ok(), Some(ms), "{text}");
    }
}

#[test]
fn ac03_b_bad_durations_are_duration_invalid() {
    for text in [
        "",
        "0",
        "0s",
        "1x",
        "s",
        "30s1m",
        "1m1m",
        "-5s",
        "99999999999999999999h",
    ] {
        assert_err(
            &load::parse_duration(text),
            "load.duration_invalid",
            &[("value", text)],
        );
    }
}

#[test]
fn ac03_c_parse_error_rate_values() {
    for (text, pct) in [
        ("1", 1.0),
        ("1%", 1.0),
        ("0.5", 0.5),
        ("100", 100.0),
        ("0", 0.0),
    ] {
        assert_eq!(load::parse_error_rate(text).ok(), Some(pct), "{text}");
    }
}

#[test]
fn ac03_d_bad_error_rates_are_threshold_invalid() {
    for text in ["101", "-1", "abc", "", "1%%"] {
        assert_err(
            &load::parse_error_rate(text),
            "load.threshold_invalid",
            &[("value", text)],
        );
    }
}

#[test]
fn ac12_a_nearest_rank() {
    let hundred: Vec<u32> = (1..=100).collect();
    assert_eq!(load::nearest_rank(&hundred, 50), 50);
    assert_eq!(load::nearest_rank(&hundred, 95), 95);
    assert_eq!(load::nearest_rank(&hundred, 99), 99);
    assert_eq!(load::nearest_rank(&[10, 20, 30], 50), 20);
    assert_eq!(load::nearest_rank(&[10, 20, 30], 99), 30);
    assert_eq!(load::nearest_rank(&[7], 1), 7);
    assert_eq!(load::nearest_rank(&[], 95), 0);
}

#[test]
fn ac12_b_one_bucket_per_second() {
    let mut m = load::Metrics::new();
    m.record(100, ok_sample(1_000));
    m.record(900, ok_sample(3_000));
    let mut not_found = ok_sample(2_000);
    not_found.status = Some(404);
    m.record(1_200, not_found);
    let mut server_error = ok_sample(4_000);
    server_error.status = Some(503);
    m.record(1_300, server_error);
    m.dropped(1_500);
    m.active(999, 2);
    m.active(1_999, 3);
    let s = m.finish(2_000);
    assert_eq!(s.buckets.len(), 2, "{:?}", s.buckets);
    let (a, b) = (&s.buckets[0], &s.buckets[1]);
    assert_eq!(
        (a.at_ms, a.width_ms, b.at_ms, b.width_ms),
        (0, 1000, 1000, 1000)
    );
    assert_eq!((a.requests, a.errors, a.dropped, a.vus), (2, 0, 0, 2));
    assert_eq!((a.status_2xx, a.p50_us, a.p95_us), (2, 1_000, 3_000));
    assert_eq!((b.requests, b.dropped, b.vus), (2, 1, 3));
    assert_eq!((b.status_2xx, b.status_4xx, b.status_5xx), (0, 1, 1));
    assert_eq!((b.p50_us, b.p99_us), (2_000, 4_000));
}

#[test]
fn ac12_c_totals() {
    let mut m = load::Metrics::new();
    for i in 0..200u32 {
        let mut s = ok_sample(1_000 + i);
        if i < 3 {
            s.error = Some("assert.mismatch".into());
        }
        m.record(u64::from(i) * 10, s);
    }
    let t = m.finish(4_000).totals;
    assert_eq!((t.requests, t.errors), (200, 3));
    assert!((t.error_rate - 1.5).abs() < 1e-9, "{t:?}");
    assert!((t.rps - 50.0).abs() < 1e-9, "{t:?}");
    assert_eq!((t.min_us, t.max_us), (1_000, 1_199));
    assert_eq!((t.p50_us, t.p95_us, t.p99_us), (1_099, 1_189, 1_197));
    let none = load::Metrics::new().finish(1_000).totals;
    assert_eq!((none.requests, none.error_rate), (0, 0.0));
}

#[test]
fn ac12_d_transport_errors_count_without_latency() {
    let mut m = load::Metrics::new();
    m.record(10, ok_sample(5_000));
    m.record(20, transport("http.connect"));
    let s = m.finish(1_000);
    assert_eq!((s.totals.requests, s.totals.errors), (2, 1));
    assert_eq!(
        (s.totals.min_us, s.totals.p50_us, s.totals.max_us),
        (5_000, 5_000, 5_000)
    );
    assert_eq!(s.buckets[0].p99_us, 5_000);
}

#[test]
fn ac12_e_errors_by_code_top_ten() {
    let mut m = load::Metrics::new();
    // `c00` once … `c11` twelve times; `b10` ties `c10` (11 times).
    for (n, code) in (1..=12u32).zip((0..12).map(|i| format!("c{i:02}"))) {
        for _ in 0..n {
            m.record(0, transport(&code));
        }
    }
    for _ in 0..11 {
        m.record(0, transport("b10"));
    }
    let got: Vec<(String, u32)> = m
        .finish(1_000)
        .errors_by_code
        .into_iter()
        .map(|e| (e.code, e.count))
        .collect();
    let want: Vec<(String, u32)> = [
        ("c11", 12),
        ("b10", 11),
        ("c10", 11),
        ("c09", 10),
        ("c08", 9),
        ("c07", 8),
        ("c06", 7),
        ("c05", 6),
        ("c04", 5),
        ("c03", 4),
    ]
    .into_iter()
    .map(|(c, n)| (c.to_string(), n))
    .collect();
    assert_eq!(got, want);
}

#[test]
fn ac12_f_connect_and_tls_p50() {
    let mut m = load::Metrics::new();
    for (connect, tls) in [(10, 0), (20, 5), (30, 7)] {
        m.record(
            0,
            load::Sample {
                connect_us: connect,
                tls_us: tls,
                ..ok_sample(1_000)
            },
        );
    }
    m.record(
        0,
        load::Sample {
            connect_us: 999,
            tls_us: 999,
            ..transport("http.connect")
        },
    );
    let s = m.finish(1_000);
    assert_eq!((s.connect_p50_us, s.tls_p50_us), (20, 5));
}

#[test]
fn ac12_g_long_tests_merge_buckets_from_samples() {
    let mut m = load::Metrics::new();
    for sec in 0..400u64 {
        let latency = if sec % 2 == 0 { 1_000 } else { 9_000 };
        for k in 0..10 {
            m.record(sec * 1_000 + k * 50, ok_sample(latency));
        }
        m.active(sec * 1_000 + 999, if sec % 2 == 0 { 4 } else { 2 });
    }
    let s = m.finish(400_000);
    assert_eq!(s.buckets.len(), 200);
    let b = &s.buckets[0];
    assert_eq!((b.at_ms, b.width_ms, b.requests, b.vus), (0, 2_000, 20, 4));
    assert_eq!((b.p50_us, b.p95_us), (1_000, 9_000));
    assert_eq!(s.buckets[199].at_ms, 398_000);

    let mut m = load::Metrics::new();
    for sec in 0..300u64 {
        m.record(sec * 1_000, ok_sample(1_000));
    }
    assert_eq!(m.finish(300_000).buckets.len(), 300);
}

#[test]
fn ac13_a_axis_of_two_minutes() {
    let a = chart::axis(183.0, 120_000);
    assert_eq!(a.y_max, 200.0);
    assert_eq!(a.y_ticks, vec![0.0, 50.0, 100.0, 150.0, 200.0]);
    let at: Vec<u64> = a.x_ticks.iter().map(|t| t.at_ms).collect();
    assert_eq!(at, vec![0, 30_000, 60_000, 90_000, 120_000]);
    assert_eq!(labels(&a), ["0:00", "0:30", "1:00", "1:30", "2:00"]);
}

#[test]
fn ac13_b_axis_steps() {
    let a = chart::axis(1000.0, 600_000);
    assert_eq!(a.y_max, 1000.0);
    assert_eq!(
        labels(&a),
        ["0:00", "2:00", "4:00", "6:00", "8:00", "10:00"]
    );
    let a = chart::axis(1001.0, 30_000);
    assert_eq!(a.y_max, 2000.0);
    assert_eq!(labels(&a), ["0:00", "0:10", "0:20", "0:30"]);
}

#[test]
fn ac13_c_axis_edges() {
    let a = chart::axis(0.0, 0);
    assert_eq!(a.y_max, 1.0);
    assert_eq!(a.y_ticks, vec![0.0, 0.25, 0.5, 0.75, 1.0]);
    assert_eq!(labels(&a), ["0:00"]);
    let a = chart::axis(4.2, 2_000);
    assert_eq!(a.y_max, 5.0);
    assert_eq!(labels(&a), ["0:00", "0:01", "0:02"]);
    assert_eq!(chart::axis(-3.0, 1_000).y_max, 1.0);
}

fn totals(requests: u32, errors: u32, p95_us: u32) -> LoadTotals {
    LoadTotals {
        requests,
        errors,
        error_rate: if requests == 0 {
            0.0
        } else {
            f64::from(errors) * 100.0 / f64::from(requests)
        },
        p95_us,
        ..LoadTotals::default()
    }
}

#[test]
fn ac15_a_both_thresholds_in_order() {
    let got = load::evaluate_thresholds(
        &LoadThresholds {
            max_error_rate_pct: Some(1.0),
            max_p95_ms: Some(250),
        },
        &totals(200, 3, 310_000),
    );
    let got: Vec<_> = got
        .iter()
        .map(|r| (r.kind, r.limit, r.actual, r.passed))
        .collect();
    assert_eq!(
        got,
        vec![
            (LoadThresholdKind::ErrorRate, 1.0, 1.5, false),
            (LoadThresholdKind::P95, 250.0, 310.0, false),
        ]
    );
}

#[test]
fn ac15_b_unset_equal_and_empty() {
    let t = totals(200, 3, 310_000);
    assert!(load::evaluate_thresholds(&LoadThresholds::default(), &t).is_empty());
    let equal = load::evaluate_thresholds(
        &LoadThresholds {
            max_error_rate_pct: Some(1.5),
            max_p95_ms: Some(310),
        },
        &t,
    );
    assert!(
        equal.iter().all(|r| r.passed) && equal.len() == 2,
        "{equal:?}"
    );
    let zero = load::evaluate_thresholds(
        &LoadThresholds {
            max_error_rate_pct: None,
            max_p95_ms: Some(100),
        },
        &totals(0, 0, 0),
    );
    assert_eq!(zero.len(), 1);
    assert_eq!(
        (zero[0].kind, zero[0].actual, zero[0].passed),
        (LoadThresholdKind::P95, 0.0, true)
    );
}
