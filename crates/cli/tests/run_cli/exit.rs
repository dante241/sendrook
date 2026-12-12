//! Exit codes of `sendrook run`: 0 pass, 1 test failures only, 2 any error, 130 cancel.

use std::fs;
#[cfg(unix)]
use std::time::Duration;

use crate::support::*;

#[test]
fn ac17_a_passing_run_exits_0() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_b_test_failure_only_exits_1() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(MISSING)]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_c_error_wins_over_failure_and_bail_stops_at_the_failure() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(BROKEN)]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    let out = fx.run(&[&fx.path(BROKEN), "--bail"]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
}

#[cfg(unix)]
#[test]
fn ac17_d_sigint_exits_130_quickly() {
    let fx = Shop::new();
    let (out, took) = fx.interrupted(&["run", &fx.path(SLOW)]);
    assert_eq!(out.status.code(), Some(130), "stderr: {}", stderr(&out));
    assert!(took < Duration::from_secs(2), "took {took:?}");
}

#[test]
fn ac17_e_untrusted_run_exits_0() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let out = fx.run(&[&clone.join(SHOP).to_string_lossy()]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_f_unwritable_report_exits_2_with_cli_io() {
    let fx = Shop::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let report = file.join("r.json");
    let out = fx.run(&[
        &fx.path(CUSTOMERS),
        "--reporter-json-export",
        &report.to_string_lossy(),
    ]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr(&out));
    assert!(stderr_has(&out, "error[cli.io]"), "{}", stderr(&out));
    // The message names the report file, not "the response".
    let err = stderr(&out);
    assert!(err.contains(&*report.to_string_lossy()), "{err}");
    assert!(!err.contains("response"), "{err}");
}

#[test]
fn closed_stdout_does_not_panic() {
    let fx = Shop::new();
    for format in ["human", "json"] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = fx
            .std_command()
            .args([
                "run",
                &fx.path(SHOP),
                "--env",
                "Staging",
                "--format",
                format,
            ])
            .stdout(writer)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{format}: {}", stderr(&out));
        assert!(!stderr(&out).contains("panicked"), "{}", stderr(&out));
    }
}
