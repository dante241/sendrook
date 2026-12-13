//! `sendrook run --reporter html` (AC-19.c, d) and its language (AC-23.d), on folder
//! `Session` of `load-api` (no prompt, no secret).

use std::fs;

use super::support::*;

const SESSION: &str = "collections/load/session";

#[test]
fn ac19_c_run_writes_three_reports_and_the_html_export() {
    let fx = LoadFx::new();
    let out = fx.cli(&[
        "run",
        &fx.path(SESSION),
        "--env",
        "Local",
        "--reporter",
        "junit,json,html",
    ]);
    exits(&out, 0);
    let dir = fx.cwd.path().join("sendrook-reports");
    let names = files_in(&dir);
    assert_eq!(names.len(), 3, "{names:?}");
    for ext in ["xml", "json", "html"] {
        assert!(
            names.iter().any(|n| n.ends_with(&format!(".{ext}"))),
            "no .{ext} in {names:?}"
        );
    }
    let html = names.iter().find(|n| n.ends_with(".html")).unwrap();
    assert!(
        fs::read_to_string(dir.join(html))
            .unwrap()
            .starts_with("<!doctype html>")
    );

    let fx = LoadFx::new();
    let out = fx.cli(&[
        "run",
        &fx.path(SESSION),
        "--env",
        "Local",
        "--reporter-html-export",
        "out/r.html",
    ]);
    exits(&out, 0);
    let text = fs::read_to_string(fx.cwd.path().join("out/r.html")).unwrap();
    assert!(text.starts_with("<!doctype html>"));
}

#[test]
fn ac19_d_unwritable_html_export_is_cli_io() {
    let fx = LoadFx::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("r.html");
    let out = fx.cli(&[
        "run",
        &fx.path(SESSION),
        "--env",
        "Local",
        "--reporter-html-export",
        &target.to_string_lossy(),
    ]);
    exits(&out, 2);
    assert!(has_error(&out, "cli.io"), "{}", output(&out));
}

#[test]
fn ac23_d_cli_lang_vi_html_report() {
    let fx = LoadFx::new();
    let out = fx.cli(&[
        "--lang",
        "vi",
        "run",
        &fx.path(SESSION),
        "--env",
        "Local",
        "--reporter",
        "html",
    ]);
    exits(&out, 0);
    let dir = fx.cwd.path().join("sendrook-reports");
    let names = files_in(&dir);
    assert_eq!(names.len(), 1, "{names:?}");
    let text = fs::read_to_string(dir.join(&names[0])).unwrap();
    assert!(text.contains("<html lang=\"vi\">"), "{text}");
}
