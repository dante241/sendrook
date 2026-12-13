//! Literal reports for the renderer tests: run `shop`, load tests `spike` and `empty`,
//! plus helpers that read `report.ftl` and the visible text of a page.

use std::collections::BTreeMap;
use std::path::Path;

use sendrook_engine::chart;
use sendrook_i18n::Translator;
use sendrook_model::{
    Diagnostic, ErrorCount, HeaderOrigin, HttpVersion, Id, LoadBucket, LoadConfig, LoadReport,
    LoadTargetRequest, LoadThresholdKind, LoadTotals, RunItem, RunIteration, RunOutcome, RunReport,
    RunTargetInfo, RunTargetKind, RunTotals, SentHeader, SentRequest, ThresholdResult,
};

use super::report::test;

/// 2026-12-13T10:00:00Z.
pub const STARTED: u64 = 1_797_156_000_000;

fn target(name: &str) -> RunTargetInfo {
    RunTargetInfo {
        kind: RunTargetKind::Collection,
        id: Id::new(),
        name: name.into(),
    }
}

/// `http.connect` of the `Down` item.
pub fn connect_error() -> Diagnostic {
    Diagnostic::new("http.connect", "cannot connect")
        .arg("addr", "127.0.0.1:9")
        .arg("message", "connection refused")
}

fn item(name: &str, path: &str, status: Option<u16>, ms: u64, passed: Option<bool>) -> RunItem {
    let tests = match passed {
        Some(true) => vec![test("Status == 200", true, None, 100)],
        Some(false) => vec![test(
            "Status == 200",
            false,
            Some("expected 200, got 404"),
            100,
        )],
        None => vec![],
    };
    let outcome = match passed {
        Some(true) => RunOutcome::Passed,
        Some(false) => RunOutcome::Failed,
        None => RunOutcome::Error,
    };
    let sent = status.map(|_| SentRequest {
        method: "GET".into(),
        url: format!("https://shop.example{}", path.replace("{{baseUrl}}", "")),
        version: HttpVersion::Http11,
        headers: vec![SentHeader {
            name: "Authorization".into(),
            value: "***".into(),
            origin: HeaderOrigin::auto(),
        }],
        body_size: 0,
    });
    RunItem {
        request_id: Id::new(),
        name: name.into(),
        path: format!("Shop API / {name}"),
        method: "GET".into(),
        url: path.into(),
        status,
        reason: None,
        elapsed_us: ms * 1_000,
        outcome,
        response_headers: vec![],
        timing: None,
        tests,
        warnings: vec![],
        script_logs: vec![],
        sent,
        error: status.is_none().then(connect_error),
    }
}

fn iteration(index: u32, customer: &str) -> RunIteration {
    RunIteration {
        index,
        data: BTreeMap::from([("customer".into(), customer.into())]),
        duration_us: 30_000,
        items: vec![
            item(
                "Get order",
                "{{baseUrl}}/orders/1",
                Some(200),
                12,
                Some(true),
            ),
            item(
                "Bad <b>&\"'x",
                "{{baseUrl}}/orders/5?token=***",
                Some(404),
                9,
                Some(false),
            ),
            item("Down", "{{baseUrl}}/down", None, 3, None),
        ],
    }
}

/// `Shop API`, environment `Staging`: 2 iterations (`customer` = `acme`, `globex`) of
/// `Get order` (200, test passes), `Bad <b>&"'x` (404, test fails), `Down` (`http.connect`).
pub fn shop() -> RunReport {
    let iterations = vec![iteration(0, "acme"), iteration(1, "globex")];
    RunReport {
        target: target("Shop API"),
        environment: Some("Staging".into()),
        iteration_count: 2,
        data_file: None,
        data_rows: 2,
        delay_ms: 0,
        stop_on_failure: false,
        request_ids: iterations[0].items.iter().map(|i| i.request_id).collect(),
        started_unix_ms: STARTED,
        finished_unix_ms: STARTED + 60,
        duration_us: 60_000,
        iterations,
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

/// Second `i` of `spike`: 200 requests (150 in the first, which dropped 50), one error a
/// second from 60 s to 107 s; p99 peaks at 459.5 ms.
fn bucket(i: u64) -> LoadBucket {
    let n = i as u32;
    let requests = if i == 0 { 150 } else { 200 };
    let errors = u32::from((60..108).contains(&i));
    LoadBucket {
        at_ms: i * 1_000,
        width_ms: 1_000,
        requests,
        errors,
        dropped: if i == 0 { 50 } else { 0 },
        vus: 50,
        p50_us: 40_000 + n * 100,
        p95_us: 300_000 + n * 100,
        p99_us: 400_000 + n * 500,
        status_2xx: requests - errors,
        status_3xx: 0,
        status_4xx: 0,
        status_5xx: 0,
    }
}

/// `Checkout`: 50 VUs at 200 RPS for 2m with a 30s ramp-up, 120 one-second buckets.
pub fn spike() -> LoadReport {
    let buckets: Vec<LoadBucket> = (0..120).map(bucket).collect();
    let p99_ms = buckets.iter().map(|b| b.p99_us).max().unwrap_or(0) as f64 / 1_000.0;
    LoadReport {
        target: target("Checkout"),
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
            url: "{{baseUrl}}/pay?api_key=***".into(),
        }],
        started_unix_ms: STARTED,
        finished_unix_ms: STARTED + 120_000,
        elapsed_ms: 120_000,
        totals: LoadTotals {
            requests: 23_950,
            errors: 48,
            dropped: 50,
            checks_passed: 0,
            checks_failed: 0,
            error_rate: 0.2,
            rps: 199.6,
            min_us: 8_100,
            p50_us: 45_600,
            p95_us: 310_000,
            p99_us: 420_300,
            max_us: 980_000,
        },
        connect_p50_us: 12_500,
        tls_p50_us: 8_200,
        buckets,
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
            ThresholdResult {
                kind: LoadThresholdKind::ErrorRate,
                limit: 1.0,
                actual: 0.2,
                passed: true,
            },
            ThresholdResult {
                kind: LoadThresholdKind::P95,
                limit: 250.0,
                actual: 310.0,
                passed: false,
            },
        ],
        warnings: vec![remote_target()],
        axis: chart::axis(p99_ms, 120_000),
        cancelled: false,
        error: None,
    }
}

/// `load.remote_target` for `api.example.com`.
pub fn remote_target() -> Diagnostic {
    Diagnostic::new("load.remote_target", "sends to api.example.com").arg("host", "api.example.com")
}

/// `spike` cancelled before its first request: no bucket, no request.
pub fn empty() -> LoadReport {
    let mut r = spike();
    r.buckets.clear();
    r.totals = LoadTotals::default();
    r.errors_by_code.clear();
    r.connect_p50_us = 0;
    r.tls_p50_us = 0;
    r.finished_unix_ms = STARTED;
    r.elapsed_ms = 0;
    r.axis = chart::axis(0.0, 0);
    r.cancelled = true;
    r
}

/// `text` with `& < > " '` as the HTML entities the renderer writes.
pub fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Message `key` without args, escaped as in the page.
pub fn label(t: &Translator, key: &str) -> String {
    esc(&t.message(key, &BTreeMap::new()))
}

/// The page without its `<style>` block and without any tag.
pub fn visible(html: &str) -> String {
    let mut text = html.to_owned();
    if let (Some(a), Some(b)) = (text.find("<style"), text.find("</style>")) {
        text.replace_range(a..b + "</style>".len(), " ");
    }
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// The `<svg …>…</svg>` element whose opening tag carries `aria-label="<aria>"`.
pub fn svg<'a>(html: &'a str, aria: &str) -> &'a str {
    let needle = format!("aria-label=\"{aria}\"");
    let at = html
        .find(&needle)
        .unwrap_or_else(|| panic!("no svg {aria}"));
    let start = html[..at].rfind("<svg").expect("svg start");
    let end = at + html[at..].find("</svg>").expect("svg end");
    &html[start..end]
}

/// `(key, value)` of every message of `locales/<lang>/report.ftl`, value as written.
pub fn ftl(lang: &str) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("report.ftl");
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    source
        .lines()
        .filter(|l| !l.starts_with(['#', ' ', '\t', '.']) && !l.trim().is_empty())
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}
