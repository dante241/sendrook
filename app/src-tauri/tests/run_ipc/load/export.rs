//! Report name, `load_export`, and the report folder (`load_report_list`,
//! `load_report_open` refusals; opening a real file is an OS effect, not tested).

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_engine::i18n::Translator;
use sendrook_model::{LoadReport, ReportKind};
use serde_json::{Value, json};

use super::fixture::*;
use crate::support::*;

/// `^[a-z0-9-]+-load-\d{8}-\d{6}\.<ext>$`
fn is_report_name(name: &str, ext: &str) -> bool {
    let Some(stem) = name.strip_suffix(&format!(".{ext}")) else {
        return false;
    };
    let Some((slug, stamp)) = stem.rsplit_once("-load-") else {
        return false;
    };
    let slug_ok = slug
        .bytes()
        .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'));
    let (day, time) = stamp.split_at(8.min(stamp.len()));
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|c| c.is_ascii_digit());
    !slug.is_empty()
        && slug_ok
        && digits(day, 8)
        && time.len() == 7
        && digits(&time[1..], 6)
        && time.starts_with('-')
}

#[test]
fn ac10_a_report_names_are_slug_load_stamp_html_and_json() {
    let fx = load_fx();
    run_short(&fx);
    for ext in ["html", "json"] {
        let name = ok(&fx.lt, "load_report_name", json!({ "kind": ext }));
        assert!(is_report_name(name.as_str().unwrap(), ext), "{name}");
    }
}

#[test]
fn ac10_b_export_writes_the_report_bytes_default_folder_or_given_path() {
    let fx = load_fx_lang(Some("vi"));
    let report = report_of(&run_short(&fx));
    let name = ok(&fx.lt, "load_report_name", json!({ "kind": "html" }));
    let html = ok(
        &fx.lt,
        "load_export",
        json!({ "kind": "html", "path": null }),
    );
    let html = PathBuf::from(html.as_str().unwrap());
    let folder = fx.root().join("sendrook-reports");
    assert_eq!(html, folder.join(name.as_str().unwrap()));
    let text = fs::read_to_string(&html).unwrap();
    assert!(
        text.starts_with("<!doctype html>"),
        "{}",
        &text[..60.min(text.len())]
    );
    assert!(text.contains("<html lang=\"vi\""), "settings language");

    let out = tempfile::tempdir().unwrap();
    let to = out.path().join("results.json");
    let got = ok(&fx.lt, "load_export", json!({ "kind": "json", "path": to }));
    assert_eq!(PathBuf::from(got.as_str().unwrap()), to);
    let want = out.path().join("want.json");
    let report: LoadReport = serde_json::from_value(report).unwrap();
    let vi = Translator::new("vi");
    sendrook_engine::report::write_load_report(&report, ReportKind::Json, &want, &vi).unwrap();
    assert_eq!(fs::read(&to).unwrap(), fs::read(&want).unwrap());
}

#[test]
fn ac10_c_export_without_a_report_or_of_junit_fails_with_its_code() {
    let fx = load_fx();
    let id = run_id();
    start(&fx.lt, &id, fx.health, spec("x", "", "2s", "0")).unwrap_err();
    for kind in ["html", "json"] {
        let e = err(&fx.lt, "load_export", json!({ "kind": kind, "path": null }));
        assert_eq!(code(&e), "load.no_report", "{kind}: {e}");
    }
    run_short(&fx);
    let e = err(
        &fx.lt,
        "load_export",
        json!({ "kind": "junit", "path": null }),
    );
    assert_eq!(code(&e), "report.unsupported", "{e}");
}

/// Writes `name` with `body`, modified at `secs` after the epoch.
fn put_at(dir: &std::path::Path, name: &str, body: &str, secs: u64) {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

#[test]
fn ac10_d_report_list_is_top_level_html_newest_first() {
    let fx = load_fx();
    assert_eq!(
        ok(&fx.lt, "load_report_list", json!({})),
        json!([]),
        "no folder"
    );
    let dir = fx.root().join("sendrook-reports");
    fs::create_dir_all(dir.join("old")).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    put_at(&dir, "a.html", "<p>a</p>", now - 300);
    put_at(&dir, "b.html", "<p>bb</p>", now - 60);
    put_at(&dir, "c.json", "{}", now);
    put_at(&dir.join("old"), "d.html", "x", now);
    let list = ok(&fx.lt, "load_report_list", json!({}));
    let want = json!([
        { "name": "b.html", "modified_unix_ms": (now - 60) * 1000, "size": 9 },
        { "name": "a.html", "modified_unix_ms": (now - 300) * 1000, "size": 8 },
    ]);
    assert_eq!(list, want);
}

#[test]
fn ac10_e_report_open_takes_only_an_existing_bare_html_name() {
    let fx = load_fx();
    let dir = fx.root().join("sendrook-reports");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("x.json"), "{}").unwrap();
    for name in ["../x.html", "a/b.html", "a\\b.html", ".."] {
        let e = err(&fx.lt, "load_report_open", json!({ "name": name }));
        assert_eq!(code(&e), "workspace.path_outside", "{name}: {e}");
    }
    for name in ["x.json", "missing.html"] {
        let e: Value = err(&fx.lt, "load_report_open", json!({ "name": name }));
        assert_eq!(code(&e), "saved.not_found", "{name}: {e}");
        assert_eq!(e["detail"]["id"], name, "{e}");
    }
}
