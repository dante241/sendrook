//! Report documents and files: `load_json` / `write_load_report` (AC-14.a–f), the HTML kind
//! of run reports (AC-19.a, b).

use std::fs;
use std::path::Path;

use sendrook_engine::i18n::Translator;
use sendrook_model::ReportKind;
use sendrook_report as report;

use super::support::*;

/// Top-level keys of a `LoadReport` (Hợp đồng chung › Model) plus `schema`.
const LOAD_KEYS: [&str; 18] = [
    "schema",
    "target",
    "environment",
    "config",
    "requests",
    "started_unix_ms",
    "finished_unix_ms",
    "elapsed_ms",
    "totals",
    "connect_p50_us",
    "tls_p50_us",
    "buckets",
    "errors_by_code",
    "thresholds",
    "warnings",
    "axis",
    "cancelled",
    "error",
];

fn en() -> Translator {
    Translator::new("en")
}

#[test]
fn ac14_a_load_json_schema_and_keys() {
    let doc = report::load_json(&spike());
    assert_eq!(doc["schema"], "sendrook.load/1");
    let mut keys: Vec<&str> = doc
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    let mut want = LOAD_KEYS.to_vec();
    want.sort();
    assert_eq!(keys, want);
    assert_eq!(doc["totals"]["requests"], 23_950);
}

#[test]
fn ac14_b_write_json_and_html_and_write_errors() {
    let dir = tempfile::tempdir().unwrap();
    let r = spike();
    let json = dir.path().join("new/deeper/x.json");
    report::write_load_report(&r, ReportKind::Json, &json, &en()).unwrap();
    assert_eq!(
        fs::read_to_string(&json).unwrap(),
        format!("{}\n", report::load_json(&r))
    );
    let html = dir.path().join("other/x.html");
    report::write_load_report(&r, ReportKind::Html, &html, &en()).unwrap();
    assert_eq!(
        fs::read_to_string(&html).unwrap(),
        report::load_html(&r, &en())
    );
    let file = dir.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let through = file.join("x.json");
    let e = report::write_load_report(&r, ReportKind::Json, &through, &en()).unwrap_err();
    assert_eq!(e.code(), "run.report_write");
    let args = e.args();
    assert_eq!(
        args.get("path").map(String::as_str),
        Some(&*through.to_string_lossy())
    );
    assert!(
        args.get("message").is_some_and(|m| !m.is_empty()),
        "{args:?}"
    );
}

#[test]
fn ac14_c_junit_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.xml");
    let r = report::write_load_report(&spike(), ReportKind::Junit, &path, &en());
    assert_err(&r, "report.unsupported", &[("kind", "junit")]);
    assert!(!path.exists());
}

#[tokio::test]
async fn ac14_d_template_url_masked_and_no_query_secret() {
    let fx = load_fx().await;
    let r = fx.report(fx.ids.key, short()).await;
    assert_eq!(r.requests[0].url, "{{baseUrl}}/ok?api_key=***");
    let plan = fx.plan(fx.ids.key, &short()).await.unwrap();
    assert_eq!(plan.requests[0].url, "{{baseUrl}}/ok?api_key=***");
    let json = report::load_json(&r).to_string();
    assert!(json.contains("api_key=***"), "{json}");
    assert!(!json.contains("abc123"));
    assert!(!report::load_html(&r, &en()).contains("abc123"));
}

#[tokio::test]
async fn ac14_e_no_secret_in_load_documents() {
    let fx = load_fx().await;
    let r = fx.report(fx.ids.echo, short()).await;
    assert!(r.totals.requests > 0);
    assert!(!report::load_json(&r).to_string().contains(SECRET));
    assert!(!report::load_html(&r, &en()).contains(SECRET));
}

#[test]
fn ac14_f_empty_report_is_a_valid_document() {
    let doc = report::load_json(&empty());
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert_eq!(doc["buckets"], serde_json::json!([]));
    assert_eq!(doc["cancelled"], true);
}

#[test]
fn ac19_a_default_report_path_by_kind() {
    let d = Path::new("d");
    for (kind, ext) in [
        (ReportKind::Html, "html"),
        (ReportKind::Junit, "xml"),
        (ReportKind::Json, "json"),
    ] {
        assert_eq!(
            report::default_report_path(d, "Shop API", SHOP_STARTED_MS, kind),
            d.join(format!("shop-api-20261213-100000.{ext}"))
        );
    }
}

#[test]
fn ac19_b_written_run_reports() {
    let dir = tempfile::tempdir().unwrap();
    let shop = shop();
    let t = en();
    let html = dir.path().join("r.html");
    report::write_run_report(&shop, ReportKind::Html, &html, &t).unwrap();
    assert_eq!(
        fs::read_to_string(&html).unwrap(),
        report::run_html(&shop, &t)
    );
    assert!(
        fs::read_to_string(&html)
            .unwrap()
            .starts_with("<!doctype html>")
    );
    let xml = dir.path().join("r.xml");
    report::write_run_report(&shop, ReportKind::Junit, &xml, &t).unwrap();
    assert_eq!(fs::read_to_string(&xml).unwrap(), report::run_junit(&shop));
    let json = dir.path().join("r.json");
    report::write_run_report(&shop, ReportKind::Json, &json, &t).unwrap();
    assert_eq!(
        fs::read_to_string(&json).unwrap(),
        format!("{}\n", report::run_json(&shop))
    );
}
