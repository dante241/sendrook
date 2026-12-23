//! `run_report_name` / `run_export` of the HTML kind (AC-24.e), its language (AC-23.e) and
//! the regenerated bindings (AC-01.d).

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_engine::i18n::Translator;
use serde_json::json;

use super::support::*;

/// Whether `name` is `<stem>-<YYYYMMDD-HHMMSS>.<ext>`.
fn stamped(name: &str, stem: &str, ext: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(stem)
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_suffix(&format!(".{ext}")))
    else {
        return false;
    };
    let b = rest.as_bytes();
    b.len() == 15
        && b.iter().enumerate().all(|(i, c)| {
            if i == 8 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn export_to(fx: &ExportFx, path: Option<&Path>) -> PathBuf {
    let written = ok(
        &fx.runner,
        "run_export",
        json!({ "kind": "html", "path": path }),
    );
    PathBuf::from(written.as_str().expect("a path"))
}

/// `lang` of the `<html>` tag of `text`.
fn html_lang(text: &str) -> String {
    let at = text.find("<html lang=\"").expect("no <html lang=") + "<html lang=\"".len();
    text[at..at + text[at..].find('"').unwrap()].to_string()
}

#[test]
fn ac24_e_report_name_and_export_html() {
    let fx = export_fx(None);
    let name = ok(&fx.runner, "run_report_name", json!({ "kind": "html" }));
    let name = name.as_str().unwrap().to_string();
    assert!(stamped(&name, "load", "html"), "{name}");

    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("out").join("r.html");
    assert_eq!(export_to(&fx, Some(&to)), to);
    assert!(
        fs::read_to_string(&to)
            .unwrap()
            .starts_with("<!doctype html>")
    );

    let got = export_to(&fx, None);
    let name = ok(&fx.runner, "run_report_name", json!({ "kind": "html" }));
    let want = fx
        .ws
        .root()
        .join("sendrook-reports")
        .join(name.as_str().unwrap());
    assert_eq!(
        dunce::canonicalize(&got).unwrap(),
        dunce::canonicalize(want).unwrap()
    );
    assert!(
        fs::read_to_string(&got)
            .unwrap()
            .starts_with("<!doctype html>")
    );
}

#[test]
fn ac23_e_export_follows_the_settings_language() {
    let fx = export_fx(Some("vi"));
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("r.html");
    export_to(&fx, Some(&to));
    assert_eq!(html_lang(&fs::read_to_string(&to).unwrap()), "vi");

    let fx = export_fx(None);
    let snap = ok(&fx.main, "settings_get", json!({}));
    assert!(snap["settings"]["language"].is_null(), "{snap}");
    let to = dir.path().join("sys.html");
    export_to(&fx, Some(&to));
    let system = sys_locale::get_locale().unwrap_or_default();
    assert_eq!(
        html_lang(&fs::read_to_string(&to).unwrap()),
        Translator::new(&system).lang()
    );
}

#[test]
fn ac01_d_bindings_have_html_kind_and_load_types() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = fs::read_to_string(path).unwrap();
    assert!(
        ts.contains(r#"export type ReportKind = "junit" | "json" | "html""#),
        "ReportKind lacks html"
    );
    // The load report and events are exported once the LoadTest window consumes them.
    for name in ["LoadReport", "LoadEvent"] {
        assert!(
            ts.contains(&format!("export type {name} ")),
            "{name} is not exported to the UI"
        );
    }
}
