//! `run_report_name` / `run_export` (JUnit, JSON, HTML) of the report kept for the Runner window.

use std::fs;
use std::path::Path;

use sendrook_model::RunReport;
use sendrook_report::{run_json, run_junit};
use serde_json::{Value, json};

use crate::support::*;

/// Runs `[Get json]` (bearer token `s3cret`) to the end; returns its report.
fn run_once(f: &Fx) -> RunReport {
    let id = run_id();
    let events = record(&f.runner, &format!("run://{id}"));
    let opts = options(&[&f.ws.get_json], 1);
    ok(&f.runner, "run_start", start_args(&id, &f.ws.shop, opts));
    let all = finished(&events);
    serde_json::from_value(all.last().unwrap()["Completed"].clone()).unwrap()
}

fn name(f: &Fx, kind: &str) -> String {
    let v = ok(&f.runner, "run_report_name", json!({ "kind": kind }));
    v.as_str().unwrap().to_owned()
}

fn export(f: &Fx, kind: &str, path: Value) -> Result<Value, Value> {
    invoke(
        &f.runner,
        "run_export",
        json!({ "kind": kind, "path": path }),
    )
}

/// `shop-<8 digits>-<6 digits>.<ext>`
fn is_report_name(name: &str, ext: &str) -> bool {
    let Some(stamp) = name.strip_prefix("shop-").and_then(|s| s.strip_suffix(ext)) else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    stamp.len() == 16
        && digits(&stamp[..8])
        && &stamp[8..9] == "-"
        && digits(&stamp[9..15])
        && &stamp[15..] == "."
}

/// Like `fx(true)`, with the user settings file holding `{"language": language}`
/// before the app starts (`settings_set` would rebuild the native menu, which the
/// mock runtime cannot do here); runs `[Get json]` once and returns the text
/// `run_export(html, path)` wrote.
fn export_html_in(language: &str) -> String {
    let data = tempfile::tempdir().unwrap();
    let settings = json!({ "language": language }).to_string();
    fs::write(data.path().join("settings.json"), settings).unwrap();
    let (_app, main) = build_mock_app(data.path());
    let srv = server();
    let ws = shop(&srv);
    let path = ws.root().to_string_lossy().into_owned();
    ok(&main, "workspace_open", json!({ "path": path }));
    ok(&main, "workspace_trust_set", json!({ "decision": "trust" }));
    let runner = open_runner(&main, &ws.shop);
    let id = run_id();
    let events = record(&runner, &format!("run://{id}"));
    let opts = options(&[&ws.get_json], 1);
    ok(&runner, "run_start", start_args(&id, &ws.shop, opts));
    finished(&events);
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("run.html");
    let args = json!({ "kind": "html", "path": file });
    invoke(&runner, "run_export", args).unwrap();
    fs::read_to_string(&file).unwrap()
}

#[test]
fn ac24_e_html_report_name_is_the_slug_and_stamp_with_html_extension() {
    let f = fx(true);
    run_once(&f);
    let html = name(&f, "html");
    assert!(is_report_name(&html, "html"), "{html}");
    let xml = name(&f, "junit");
    assert_eq!(html.trim_end_matches("html"), xml.trim_end_matches("xml"));
}

// Without a settings language the system one applies; checked by hand, since this in-process harness cannot set the system locale.
#[test]
fn ac23_e_html_export_follows_the_settings_language() {
    let vi = export_html_in("vi");
    assert!(vi.starts_with("<!doctype html>"), "{vi}");
    assert!(vi.contains(r#"<html lang="vi">"#), "{vi}");
    let en = export_html_in("en");
    assert!(en.starts_with("<!doctype html>"), "{en}");
    assert!(en.contains(r#"<html lang="en">"#), "{en}");
}

#[test]
fn ac24_e_html_export_without_path_writes_under_the_workspace_reports_folder() {
    let f = fx(true);
    run_once(&f);
    let file = name(&f, "html");
    let got = export(&f, "html", Value::Null).unwrap();
    let got = Path::new(got.as_str().unwrap()).to_path_buf();
    assert_eq!(got.file_name().unwrap().to_string_lossy(), file);
    let text = fs::read_to_string(&got).unwrap();
    assert!(text.starts_with("<!doctype html>"), "{text}");
    assert!(!text.contains("s3cret"), "{text}");
    let dir = dunce::canonicalize(got.parent().unwrap()).unwrap();
    let want = dunce::canonicalize(f.ws.root())
        .unwrap()
        .join("sendrook-reports");
    assert_eq!(dir, want);
}

#[test]
fn ac25_c_without_a_report_name_and_export_are_run_no_report() {
    let f = fx(true);
    let e = err(&f.runner, "run_report_name", json!({ "kind": "junit" }));
    assert_eq!(e["code"], "run.no_report", "{e}");
    let e = export(&f, "json", Value::Null).unwrap_err();
    assert_eq!(e["code"], "run.no_report", "{e}");
}

#[test]
fn ac25_b_report_name_is_the_slug_and_utc_stamp_file_name_of_the_last_run() {
    let f = fx(true);
    run_once(&f);
    let xml = name(&f, "junit");
    let json = name(&f, "json");
    assert!(is_report_name(&xml, "xml"), "{xml}");
    assert!(is_report_name(&json, "json"), "{json}");
    assert_eq!(xml.trim_end_matches("xml"), json.trim_end_matches("json"));
}

#[test]
fn ac25_b_export_writes_the_kept_report_to_the_given_path() {
    let f = fx(true);
    let report = run_once(&f);
    let out = tempfile::tempdir().unwrap();
    let xml = out.path().join("nested/run.xml");
    let got = export(&f, "junit", json!(xml)).unwrap();
    assert_eq!(got, json!(xml.to_string_lossy()));
    assert_eq!(fs::read_to_string(&xml).unwrap(), run_junit(&report));

    let path = out.path().join("run.json");
    export(&f, "json", json!(path)).unwrap();
    let written: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written, run_json(&report));
}

#[test]
fn ac25_b_export_without_path_writes_under_the_workspace_reports_folder() {
    let f = fx(true);
    run_once(&f);
    for (kind, ext) in [("junit", "xml"), ("json", "json")] {
        let file = name(&f, kind);
        assert!(file.ends_with(ext), "{file}");
        let got = export(&f, kind, Value::Null).unwrap();
        let got = Path::new(got.as_str().unwrap()).to_path_buf();
        assert!(got.is_file(), "{got:?}");
        assert_eq!(got.file_name().unwrap().to_string_lossy(), file);
        let dir = dunce::canonicalize(got.parent().unwrap()).unwrap();
        let want = dunce::canonicalize(f.ws.root())
            .unwrap()
            .join("sendrook-reports");
        assert_eq!(dir, want);
    }
}

#[test]
fn ac25_c_exported_reports_hold_no_secret() {
    let f = fx(true);
    run_once(&f);
    for kind in ["junit", "json"] {
        let got = export(&f, kind, Value::Null).unwrap();
        let text = fs::read_to_string(got.as_str().unwrap()).unwrap();
        assert!(!text.contains("s3cret"), "{kind}: {text}");
    }
}

#[test]
fn ac15_d_export_to_an_unwritable_path_is_run_report_write() {
    let f = fx(true);
    run_once(&f);
    let out = tempfile::tempdir().unwrap();
    let blocker = out.path().join("file");
    fs::write(&blocker, "x").unwrap();
    let e = export(&f, "junit", json!(blocker.join("run.xml"))).unwrap_err();
    assert_eq!(e["code"], "run.report_write", "{e}");
    assert!(e["detail"]["path"].is_string(), "{e}");
}
