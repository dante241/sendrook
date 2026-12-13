//! `sendrook run --reporter html` and `--reporter-html-export`.

use std::fs;
use std::path::Path;

use crate::support::*;

const DOCTYPE: &str = "<!doctype html>";

/// The one file of `dir` named `shop-api-<time>.<ext>`.
fn report_of(dir: &Path, ext: &str) -> String {
    let names = file_names(dir);
    let found: Vec<_> = names
        .iter()
        .filter(|n| is_report_name(n, "shop-api", ext))
        .collect();
    assert_eq!(found.len(), 1, "{ext}: {names:?}");
    fs::read_to_string(dir.join(found[0])).unwrap()
}

#[test]
fn ac19_c_reporter_junit_json_html_writes_three_files() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.root.to_string_lossy(), "--reporter", "junit,json,html"]);
    let dir = fx.cwd.path().join("sendrook-reports");
    let names = file_names(&dir);
    assert_eq!(names.len(), 3, "{names:?} stderr: {}", stderr(&out));
    for ext in ["xml", "json"] {
        report_of(&dir, ext);
    }
    let html = report_of(&dir, "html");
    assert!(html.starts_with(DOCTYPE), "{html}");
}

#[test]
fn ac19_c_html_export_writes_the_given_path() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(CUSTOMERS), "--reporter-html-export", "out/r.html"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let html = fs::read_to_string(fx.cwd.path().join("out/r.html")).unwrap();
    assert!(html.starts_with(DOCTYPE), "{html}");
}

#[test]
fn ac19_d_html_export_under_a_file_is_cli_io_exit_2() {
    let fx = Shop::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let report = file.join("x.html");
    let out = fx.run(&[
        &fx.path(CUSTOMERS),
        "--reporter-html-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    assert!(stderr_has(&out, "error[cli.io]"), "{}", stderr(&out));
}

#[test]
fn ac23_d_lang_vi_html_report_is_vietnamese() {
    let fx = Shop::new();
    let root = fx.root.to_string_lossy();
    let out = fx
        .sendrook()
        .args(["--lang", "vi", "run", &root, "--reporter", "html"])
        .args(["--env", "Staging"])
        .output()
        .unwrap();
    let dir = fx.cwd.path().join("sendrook-reports");
    assert!(dir.is_dir(), "stderr: {}", stderr(&out));
    let html = report_of(&dir, "html");
    assert!(html.contains(r#"<html lang="vi">"#), "{html}");
}
