//! A report `sendrook run` cannot write: the engine's `run.report_write` still shows as
//! `error[cli.io]`, exit 2, naming the report file (M5C AC-15.d, D43).

use std::fs;
use std::path::Path;
use std::process::Output;

use crate::support::*;

fn assert_cli_io(out: &Output, report: &Path) {
    let err = stderr(out);
    assert_eq!(out.status.code(), Some(2), "stderr: {err}");
    assert!(stderr_has(out, "error[cli.io]"), "{err}");
    assert!(err.contains(&*report.to_string_lossy()), "{err}");
    assert!(!err.contains("run.report_write"), "{err}");
}

#[test]
fn ac15_d_junit_under_a_file_is_cli_io_exit_2() {
    let fx = Shop::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let report = file.join("ci").join("r.xml");
    let out = fx.run(&[
        &fx.path(CUSTOMERS),
        "--reporter-junit-export",
        &report.to_string_lossy(),
    ]);
    assert_cli_io(&out, &report);
}

#[cfg(unix)]
#[test]
fn ac15_d_json_in_a_read_only_dir_is_cli_io_exit_2() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Shop::new();
    let dir = fx.tmp.path().join("locked");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let report = dir.join("r.json");
    let out = fx.run(&[
        &fx.path(CUSTOMERS),
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    // Root ignores the mode: nothing to check then.
    if report.exists() {
        return;
    }
    assert_cli_io(&out, &report);
}
