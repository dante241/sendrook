//! `report::write_run_report`: a run report written to a file.
//!
//! Clause map:
//! - AC-15.c: JUnit = `run_junit`, JSON = `run_json`; missing parent folders are created
//! - AC-15.d: a path that cannot be written → `run.report_write {path, message}`

use sendrook_engine::report::{self, ReportKind};
use serde_json::Value;

use crate::support::report::{broken, shop};

#[test]
fn ac15_d_unwritable_path_is_run_report_write_with_path_and_message() {
    let dir = tempfile::tempdir().unwrap();
    // A file where a parent folder should be: neither the folder nor the report can exist.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let path = blocker.join("report.json");
    for kind in [ReportKind::Json, ReportKind::Junit] {
        let e = report::write_run_report(&shop(), kind, &path).expect_err("wrote through a file");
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
    report::write_run_report(&r, ReportKind::Junit, &path).expect("write failed");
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
    report::write_run_report(&r, ReportKind::Json, &path).expect("write failed");
    let text = std::fs::read_to_string(&path).unwrap();
    let doc: Value = serde_json::from_str(&text).expect("not JSON");
    assert_eq!(doc, report::run_json(&r));
}
