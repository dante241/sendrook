//! `report::load_json`, `report::write_load_report` and `report::default_load_report_path`.
//!
//! Clause map:
//! - AC-14.a: `load_json` = `schema` `sendrook.load/1` first, then the `LoadReport` keys
//! - AC-14.b: JSON = `load_json` + `\n`, HTML = `load_html`, parents created; a file in the
//!   way → `run.report_write {path, message}`
//! - AC-14.c: JUnit → `report.unsupported {kind: junit}`, no file
//! - AC-14.f: `empty` → `buckets: []`, `cancelled: true`, a valid document

use std::path::Path;

use sendrook_i18n::Translator;
use sendrook_model::LoadReport;
use sendrook_model::ReportKind;
use sendrook_report as report;

use crate::support::load_report::{STARTED, empty, spike};
use crate::support::report::keys;

#[test]
fn ac14_a_load_json_is_schema_then_the_load_report_keys() {
    let r = spike();
    let doc = report::load_json(&r);
    let plain = serde_json::to_value(&r).unwrap();
    let mut want = vec!["schema"];
    want.extend(keys(&plain));
    assert_eq!(keys(&doc), want);
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert_eq!(report::LOAD_SCHEMA, "sendrook.load/1");
    for (k, v) in plain.as_object().unwrap() {
        assert_eq!(&doc[k], v, "key {k}");
    }
}

#[test]
fn ac14_b_json_and_html_are_written_under_new_folders() {
    let dir = tempfile::tempdir().unwrap();
    let t = Translator::new("en");
    let r = spike();
    let json = dir.path().join("a/b/x.json");
    report::write_load_report(&r, ReportKind::Json, &json, &t).unwrap();
    assert_eq!(
        std::fs::read_to_string(&json).unwrap(),
        format!("{}\n", report::load_json(&r))
    );
    let html = dir.path().join("c/x.html");
    report::write_load_report(&r, ReportKind::Html, &html, &t).unwrap();
    assert_eq!(
        std::fs::read_to_string(&html).unwrap(),
        report::load_html(&r, &t)
    );
}

#[test]
fn ac14_b_writing_through_a_file_is_run_report_write() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let path = blocker.join("x.json");
    for kind in [ReportKind::Json, ReportKind::Html] {
        let e = report::write_load_report(&spike(), kind, &path, &Translator::new("en"))
            .expect_err("wrote through a file");
        assert_eq!(e.code(), "run.report_write");
        let args = e.args();
        assert_eq!(args.get("path"), Some(&path.display().to_string()));
        assert!(
            args.get("message").is_some_and(|m| !m.is_empty()),
            "{args:?}"
        );
    }
    assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "x");
}

#[test]
fn ac14_c_junit_is_report_unsupported_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out/x.xml");
    let e = report::write_load_report(&spike(), ReportKind::Junit, &path, &Translator::new("en"))
        .expect_err("load reports have no JUnit form");
    assert_eq!(e.code(), "report.unsupported");
    assert_eq!(e.args().get("kind").map(String::as_str), Some("junit"));
    assert!(!path.exists());
    assert!(!dir.path().join("out").exists());
}

#[test]
fn ac14_f_empty_report_is_a_valid_document_without_buckets() {
    let r = empty();
    let doc = report::load_json(&r);
    assert_eq!(doc["schema"], "sendrook.load/1");
    assert_eq!(doc["buckets"], serde_json::json!([]));
    assert_eq!(doc["cancelled"], true);
    let mut fields = doc.as_object().unwrap().clone();
    fields.remove("schema");
    let back: LoadReport = serde_json::from_value(fields.into()).unwrap();
    assert_eq!(back, r);
}

#[test]
fn default_load_report_path_is_slug_load_stamp() {
    let dir = Path::new("d");
    let path = |kind| report::default_load_report_path(dir, "Checkout", STARTED, kind);
    assert_eq!(
        path(ReportKind::Json),
        Path::new("d/checkout-load-20261213-100000.json")
    );
    assert_eq!(
        path(ReportKind::Html),
        Path::new("d/checkout-load-20261213-100000.html")
    );
}
