//! The hand-built reports of the "Fixture chung", for the renderers and `summary.sh`:
//! `shop` (a run of collection `Shop API`, 2 iterations × 3 items) and the load tests
//! `spike` (collection `Checkout`, 120 one-second buckets) and `empty` (cancelled, nothing
//! sent). Only `sendrook_model` and `sendrook_engine::chart`, so the CLI suite loads this
//! file too.

#![allow(dead_code)]

use std::collections::BTreeMap;

use sendrook_engine::chart;
use sendrook_model::{
    Diagnostic, ErrorCount, HeaderOrigin, HeaderOriginKind, HttpVersion, Id, LoadBucket,
    LoadConfig, LoadReport, LoadTargetRequest, LoadThresholdKind, LoadTotals, RunItem,
    RunIteration, RunOutcome, RunReport, RunTargetInfo, RunTargetKind, RunTotals, SentHeader,
    SentRequest, TestResult, TestSource, ThresholdResult,
};

/// 2026-12-13T10:00:00Z.
pub const SHOP_STARTED_MS: u64 = 1_797_156_000_000;
pub const BAD_NAME: &str = "Bad <b>&\"'x";
pub const BAD_URL: &str = "{{baseUrl}}/orders/5?token=***";
pub const FAIL_ERROR: &str = "expected 200, got 404";

/// User text of the literals (names, URLs, data, tests, errors), as written.
pub const USER_TEXT: [&str; 16] = [
    "Shop API",
    "Staging",
    "Get order",
    BAD_NAME,
    "Down",
    "{{baseUrl}}/orders/1",
    BAD_URL,
    "{{baseUrl}}/down",
    "customer",
    "acme",
    "globex",
    "Status == 200",
    FAIL_ERROR,
    "Checkout",
    "Pay",
    "api.example.com",
];

pub fn check(name: &str, passed: bool, error: Option<&str>) -> TestResult {
    TestResult {
        name: name.into(),
        passed,
        error: error.map(Into::into),
        source: TestSource::Assertion,
        owner: "Shop API".into(),
        elapsed_us: 100,
        reason: None,
    }
}

fn sent(url: &str) -> SentRequest {
    SentRequest {
        method: "GET".into(),
        url: url.into(),
        version: HttpVersion::Http11,
        headers: vec![SentHeader {
            name: "Authorization".into(),
            value: "***".into(),
            origin: HeaderOrigin {
                kind: HeaderOriginKind::Auth,
                id: None,
                name: None,
            },
        }],
        body_size: 0,
    }
}

/// An item of `Shop API`; the outcome follows `error` then the tests.
pub fn shop_item(
    id: Id,
    name: &str,
    url: &str,
    status: Option<u16>,
    elapsed_us: u64,
    tests: Vec<TestResult>,
    error: Option<Diagnostic>,
) -> RunItem {
    let outcome = if error.is_some() {
        RunOutcome::Error
    } else if tests.iter().any(|t| !t.passed) {
        RunOutcome::Failed
    } else {
        RunOutcome::Passed
    };
    let wire = url.replace("{{baseUrl}}", "https://shop.example");
    RunItem {
        request_id: id,
        name: name.into(),
        path: format!("Shop API / {name}"),
        method: "GET".into(),
        url: url.into(),
        status,
        reason: status.map(|s| if s == 200 { "OK" } else { "Not Found" }.into()),
        elapsed_us,
        outcome,
        response_headers: vec![],
        timing: None,
        tests,
        warnings: vec![],
        script_logs: vec![],
        sent: Some(sent(&wire)),
        error,
    }
}

/// The three items of one iteration of `shop`.
fn shop_items(ids: [Id; 3]) -> Vec<RunItem> {
    vec![
        shop_item(
            ids[0],
            "Get order",
            "{{baseUrl}}/orders/1",
            Some(200),
            12_000,
            vec![check("Status == 200", true, None)],
            None,
        ),
        shop_item(
            ids[1],
            BAD_NAME,
            BAD_URL,
            Some(404),
            9_000,
            vec![check("Status == 200", false, Some(FAIL_ERROR))],
            None,
        ),
        shop_item(
            ids[2],
            "Down",
            "{{baseUrl}}/down",
            None,
            3_000,
            vec![],
            Some(Diagnostic::new("http.connect", "connection refused")),
        ),
    ]
}

/// `shop`: `Shop API` in `Staging`, iterations `customer = acme` / `customer = globex`.
pub fn shop() -> RunReport {
    let ids = [Id::new(), Id::new(), Id::new()];
    let iteration = |index: u32, customer: &str| RunIteration {
        index,
        data: BTreeMap::from([("customer".to_string(), customer.to_string())]),
        duration_us: 750_000,
        items: shop_items(ids),
    };
    RunReport {
        target: RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: Id::new(),
            name: "Shop API".into(),
        },
        environment: Some("Staging".into()),
        iteration_count: 2,
        data_file: Some("customers.csv".into()),
        data_rows: 2,
        delay_ms: 0,
        stop_on_failure: false,
        request_ids: ids.to_vec(),
        started_unix_ms: SHOP_STARTED_MS,
        finished_unix_ms: SHOP_STARTED_MS + 1_500,
        duration_us: 1_500_000,
        iterations: vec![iteration(0, "acme"), iteration(1, "globex")],
        totals: RunTotals {
            requests: 6,
            passed: 2,
            failed: 2,
            errors: 2,
            skipped: 0,
            tests: 4,
            tests_passed: 2,
            tests_failed: 2,
        },
        cancelled: false,
        stopped: false,
        error: None,
    }
}

/// `shop` with no iteration.
pub fn shop_empty() -> RunReport {
    let mut r = shop();
    r.iterations.clear();
    r.iteration_count = 0;
    r.totals = RunTotals::default();
    r
}

fn spike_bucket(i: u32) -> LoadBucket {
    let requests = if i < 50 { 199 } else { 200 };
    let errors = u32::from(i < 48);
    LoadBucket {
        at_ms: u64::from(i) * 1_000,
        width_ms: 1_000,
        requests,
        errors,
        dropped: u32::from(i < 50),
        vus: ((i + 1) * 50 / 30).min(50),
        p50_us: 140_000,
        p95_us: 300_000 + i * 100,
        p99_us: 400_000 + i * 500,
        status_2xx: requests - errors,
        status_3xx: 0,
        status_4xx: 0,
        status_5xx: 0,
    }
}

/// Largest `p99` of `spike`'s buckets, in ms.
pub const SPIKE_MAX_P99_MS: f64 = 459.5;

/// `spike`: `Checkout`, 50 VU, 200 RPS, 2 minutes, ramp-up 30 s.
pub fn spike() -> LoadReport {
    let threshold = |kind, limit, actual, passed| ThresholdResult {
        kind,
        limit,
        actual,
        passed,
    };
    LoadReport {
        target: RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: Id::new(),
            name: "Checkout".into(),
        },
        environment: Some("Staging".into()),
        config: LoadConfig {
            vus: 50,
            rps: Some(200),
            duration_ms: 120_000,
            ramp_up_ms: 30_000,
            no_limits: false,
        },
        requests: vec![LoadTargetRequest {
            id: Id::new(),
            name: "Pay".into(),
            method: "POST".into(),
            url: "{{baseUrl}}/pay".into(),
        }],
        started_unix_ms: SHOP_STARTED_MS,
        finished_unix_ms: SHOP_STARTED_MS + 120_000,
        elapsed_ms: 120_000,
        totals: LoadTotals {
            requests: 23_950,
            errors: 48,
            dropped: 50,
            checks_passed: 23_942,
            checks_failed: 8,
            error_rate: 0.2,
            rps: 199.6,
            min_us: 2_000,
            p50_us: 140_000,
            p95_us: 310_000,
            p99_us: 450_000,
            max_us: 900_000,
        },
        connect_p50_us: 1_500,
        tls_p50_us: 3_200,
        buckets: (0..120).map(spike_bucket).collect(),
        errors_by_code: vec![
            ErrorCount {
                code: "http.connect".into(),
                count: 40,
            },
            ErrorCount {
                code: "assert.mismatch".into(),
                count: 8,
            },
        ],
        thresholds: vec![
            threshold(LoadThresholdKind::ErrorRate, 1.0, 0.2, true),
            threshold(LoadThresholdKind::P95, 250.0, 310.0, false),
        ],
        warnings: vec![
            Diagnostic::new("load.remote_target", "api.example.com is not local")
                .arg("host", "api.example.com"),
        ],
        axis: chart::axis(SPIKE_MAX_P99_MS, 120_000),
        cancelled: false,
        error: None,
    }
}

/// `empty`: `spike` cancelled before anything was sent.
pub fn empty() -> LoadReport {
    LoadReport {
        finished_unix_ms: SHOP_STARTED_MS + 400,
        elapsed_ms: 400,
        totals: LoadTotals::default(),
        connect_p50_us: 0,
        tls_p50_us: 0,
        buckets: vec![],
        errors_by_code: vec![],
        thresholds: vec![],
        axis: chart::axis(0.0, 400),
        cancelled: true,
        ..spike()
    }
}
