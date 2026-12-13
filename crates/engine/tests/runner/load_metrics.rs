//! `load::nearest_rank`, `load::Metrics` and `load::evaluate_thresholds`.
//!
//! Clause map:
//! - AC-12.a: nearest-rank percentile of a sorted slice, 0 when empty
//! - AC-12.b: one bucket per second with counts, statuses, dropped and percentiles
//! - AC-12.c: totals: error rate in percent, requests per second, latencies of all samples
//! - AC-12.d: a transport error counts as request and error but has no latency
//! - AC-12.e: `errors_by_code` keeps 10 codes, count descending then code ascending
//! - AC-12.f: connect/tls p50 over the samples that got a response
//! - AC-12.g: more than 300 seconds merge adjacent buckets from their samples
//! - AC-15.a: error rate then p95 checked against their limits
//! - AC-15.b: no limits gives no results; equal to the limit passes; no requests pass

use sendrook_engine::load::{Metrics, Sample, evaluate_thresholds, nearest_rank};
use sendrook_model::{
    ErrorCount, LoadBucket, LoadThresholdKind, LoadThresholds, LoadTotals, ThresholdResult,
};

fn ok(latency_us: u32, status: u16) -> Sample {
    Sample {
        latency_us: Some(latency_us),
        connect_us: 0,
        tls_us: 0,
        status: Some(status),
        error: None,
    }
}

fn failed(code: &str) -> Sample {
    Sample {
        latency_us: None,
        connect_us: 0,
        tls_us: 0,
        status: None,
        error: Some(code.into()),
    }
}

fn timed(sample: Sample, connect_us: u32, tls_us: u32) -> Sample {
    Sample {
        connect_us,
        tls_us,
        ..sample
    }
}

#[test]
fn ac12_a_nearest_rank() {
    let hundred: Vec<u32> = (1..=100).collect();
    assert_eq!(nearest_rank(&hundred, 50), 50);
    assert_eq!(nearest_rank(&hundred, 95), 95);
    assert_eq!(nearest_rank(&hundred, 99), 99);
    assert_eq!(nearest_rank(&[10, 20, 30], 50), 20);
    assert_eq!(nearest_rank(&[10, 20, 30], 99), 30);
    assert_eq!(nearest_rank(&[7], 1), 7);
    assert_eq!(nearest_rank(&[], 95), 0);
}

#[test]
fn ac12_b_one_sample_bucket() {
    let mut m = Metrics::new();
    m.record(250, timed(ok(1000, 200), 10, 0));
    m.dropped(900);
    m.active(999, 3);
    let s = m.finish(1000);
    let expected = LoadBucket {
        at_ms: 0,
        width_ms: 1000,
        requests: 1,
        dropped: 1,
        vus: 3,
        p50_us: 1000,
        p95_us: 1000,
        p99_us: 1000,
        status_2xx: 1,
        ..LoadBucket::default()
    };
    assert_eq!(s.buckets[0], expected);
    assert_eq!(s.totals.requests, 1);
    assert_eq!(s.totals.dropped, 1);
}

#[test]
fn ac12_b_two_seconds_two_buckets() {
    let mut m = Metrics::new();
    m.record(100, ok(100, 200));
    m.record(200, ok(300, 301));
    m.record(1100, ok(500, 404));
    m.record(1200, ok(700, 503));
    m.record(1300, failed("http.connect"));
    m.dropped(1500);
    let s = m.finish(2000);
    let second = |at_ms, counts: [u32; 3], statuses: [u32; 4], pcts: [u32; 3]| LoadBucket {
        at_ms,
        width_ms: 1000,
        requests: counts[0],
        errors: counts[1],
        dropped: counts[2],
        p50_us: pcts[0],
        p95_us: pcts[1],
        p99_us: pcts[2],
        status_2xx: statuses[0],
        status_3xx: statuses[1],
        status_4xx: statuses[2],
        status_5xx: statuses[3],
        ..LoadBucket::default()
    };
    let expected = vec![
        second(0, [2, 0, 0], [1, 1, 0, 0], [100, 300, 300]),
        second(1000, [3, 1, 1], [0, 0, 1, 1], [500, 700, 700]),
    ];
    assert_eq!(s.buckets, expected);
}

#[test]
fn ac12_c_totals_over_all_samples() {
    let mut m = Metrics::new();
    for i in 0..197u32 {
        m.record(u64::from(i) * 20, ok(1000 + i, 200));
    }
    for _ in 0..3 {
        m.record(3990, failed("http.timeout"));
    }
    let t = m.finish(4000).totals;
    assert_eq!((t.requests, t.errors), (200, 3));
    assert_eq!(t.error_rate, 1.5);
    assert_eq!(t.rps, 50.0);
    assert_eq!((t.min_us, t.max_us), (1000, 1196));
    let all: Vec<u32> = (1000..1197).collect();
    assert_eq!(t.p50_us, nearest_rank(&all, 50));
    assert_eq!(t.p95_us, nearest_rank(&all, 95));
    assert_eq!(t.p99_us, nearest_rank(&all, 99));
    let empty = Metrics::new().finish(1000).totals;
    assert_eq!((empty.requests, empty.error_rate), (0, 0.0));
}

#[test]
fn ac12_d_transport_error_has_no_latency() {
    let mut m = Metrics::new();
    m.record(10, ok(800, 200));
    m.record(20, failed("http.connect"));
    let s = m.finish(1000);
    assert_eq!((s.buckets[0].requests, s.buckets[0].errors), (2, 1));
    assert_eq!((s.buckets[0].p50_us, s.buckets[0].p99_us), (800, 800));
    assert_eq!((s.totals.requests, s.totals.errors), (2, 1));
    assert_eq!((s.totals.min_us, s.totals.p50_us), (800, 800));
}

#[test]
fn ac12_e_top_ten_error_codes() {
    let mut m = Metrics::new();
    for i in 0..12 {
        let code = format!("e{i:02}");
        let times = match i {
            11 => 3,
            5 => 2,
            _ => 1,
        };
        for _ in 0..times {
            m.record(0, failed(&code));
        }
    }
    let got = m.finish(1000).errors_by_code;
    let ones = ["e00", "e01", "e02", "e03", "e04", "e06", "e07", "e08"];
    let expected: Vec<ErrorCount> = [("e11", 3), ("e05", 2)]
        .into_iter()
        .chain(ones.map(|code| (code, 1)))
        .map(|(code, count)| ErrorCount {
            code: code.into(),
            count,
        })
        .collect();
    assert_eq!(got, expected);
}

#[test]
fn ac12_f_connect_and_tls_p50_of_responses() {
    let mut m = Metrics::new();
    for (connect_us, tls_us) in [(10, 1), (20, 2), (30, 3)] {
        m.record(0, timed(ok(500, 200), connect_us, tls_us));
    }
    m.record(0, timed(failed("http.connect"), 1, 0));
    let s = m.finish(1000);
    assert_eq!((s.connect_p50_us, s.tls_p50_us), (20, 2));
}

/// One sample per 50 ms for `seconds`: 100 µs in even seconds, 1000 µs in odd ones.
fn steady(seconds: u64) -> Metrics {
    let mut m = Metrics::new();
    for second in 0..seconds {
        let latency = if second % 2 == 0 { 100 } else { 1000 };
        for k in 0..20 {
            m.record(second * 1000 + k * 50, ok(latency, 200));
        }
        m.active(second * 1000, if second % 2 == 0 { 3 } else { 7 });
    }
    m
}

#[test]
fn ac12_g_long_test_merges_pairs_from_samples() {
    let s = steady(400).finish(400_000);
    assert_eq!(s.buckets.len(), 200);
    let b = &s.buckets[1];
    assert_eq!((b.at_ms, b.width_ms, b.requests), (2000, 2000, 40));
    assert_eq!(b.vus, 7);
    // Union of 20×100 and 20×1000: rank 20 is 100, rank 38 is 1000 (not the 550 average).
    assert_eq!((b.p50_us, b.p95_us), (100, 1000));
}

#[test]
fn ac12_g_up_to_300_seconds_not_merged() {
    let s = steady(300).finish(300_000);
    assert_eq!(s.buckets.len(), 300);
    assert!(s.buckets.iter().all(|b| b.width_ms == 1000));
}

fn totals(requests: u32, errors: u32, p95_us: u32) -> LoadTotals {
    let error_rate = if requests == 0 {
        0.0
    } else {
        f64::from(errors) * 100.0 / f64::from(requests)
    };
    LoadTotals {
        requests,
        errors,
        error_rate,
        p95_us,
        ..LoadTotals::default()
    }
}

fn limits(max_error_rate_pct: Option<f64>, max_p95_ms: Option<u64>) -> LoadThresholds {
    LoadThresholds {
        max_error_rate_pct,
        max_p95_ms,
    }
}

fn result(kind: LoadThresholdKind, limit: f64, actual: f64, passed: bool) -> ThresholdResult {
    ThresholdResult {
        kind,
        limit,
        actual,
        passed,
    }
}

#[test]
fn ac15_a_error_rate_then_p95() {
    let got = evaluate_thresholds(&limits(Some(1.0), Some(250)), &totals(200, 3, 310_000));
    let expected = vec![
        result(LoadThresholdKind::ErrorRate, 1.0, 1.5, false),
        result(LoadThresholdKind::P95, 250.0, 310.0, false),
    ];
    assert_eq!(got, expected);
}

#[test]
fn ac15_b_unset_equal_and_empty() {
    assert_eq!(
        evaluate_thresholds(&limits(None, None), &totals(200, 3, 310_000)),
        vec![]
    );
    assert_eq!(
        evaluate_thresholds(&limits(Some(1.0), Some(250)), &totals(200, 2, 250_000)),
        vec![
            result(LoadThresholdKind::ErrorRate, 1.0, 1.0, true),
            result(LoadThresholdKind::P95, 250.0, 250.0, true),
        ]
    );
    assert_eq!(
        evaluate_thresholds(&limits(None, Some(100)), &totals(0, 0, 0)),
        vec![result(LoadThresholdKind::P95, 100.0, 0.0, true)]
    );
}
