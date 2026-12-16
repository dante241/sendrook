//! `report::write_run_report`: a run report written to a file.
//!
//! Clause map:
//! - AC-15.c: JUnit = `run_junit`, JSON = `run_json`; missing parent folders are created
//! - AC-15.d: a path that cannot be written → `run.report_write {path, message}`
//! - AC-19.a: `default_report_path` names an HTML report `<slug>-<stamp>.html`

use std::path::Path;

use sendrook_i18n::Translator;
use sendrook_model::ReportKind;
use sendrook_report as report;
use serde_json::Value;

use crate::support::report::{broken, shop};

#[test]
fn ac19_a_default_report_path_of_html_ends_in_html() {
    let dir = Path::new("d");
    let at = 1_797_156_000_000;
    let path = |kind| report::default_report_path(dir, "Shop API", at, kind);
    assert_eq!(
        path(ReportKind::Html),
        Path::new("d/shop-api-20261213-100000.html")
    );
    assert_eq!(
        path(ReportKind::Junit),
        Path::new("d/shop-api-20261213-100000.xml")
    );
    assert_eq!(
        path(ReportKind::Json),
        Path::new("d/shop-api-20261213-100000.json")
    );
}

#[test]
fn ac15_d_unwritable_path_is_run_report_write_with_path_and_message() {
    let dir = tempfile::tempdir().unwrap();
    // A file where a parent folder should be: neither the folder nor the report can exist.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let path = blocker.join("report.json");
    for kind in [ReportKind::Json, ReportKind::Junit] {
        let e = report::write_run_report(&shop(), kind, &path, &Translator::new("en"))
            .expect_err("wrote through a file");
        assert_eq!(e.code(), "run.report_write");
        let args = e.args();
        assert_eq!(
            args.get("path"),
            Some(&path.display().to_string()),
            "{args:?}"
        );
        assert!(
            args.get("message").is_some_and(|m| !m.is_empty()),
            "{args:?}"
        );
    }
    assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "x");
}

#[test]
fn ac15_c_junit_is_the_run_junit_text_in_new_folders() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out/ci/report.xml");
    let r = broken();
    report::write_run_report(&r, ReportKind::Junit, &path, &Translator::new("en"))
        .expect("write failed");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        report::run_junit(&r)
    );
}

#[test]
fn ac15_c_json_is_the_run_json_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/report.json");
    let r = shop();
    report::write_run_report(&r, ReportKind::Json, &path, &Translator::new("en"))
        .expect("write failed");
    let text = std::fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&text).expect("not JSON");
    assert_eq!(doc, report::run_json(&r));
}
