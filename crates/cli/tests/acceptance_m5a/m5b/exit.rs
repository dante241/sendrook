//! Exit codes of `run` and `send` (AC-17.a–g).

use std::fs;

use super::support::*;

fn code(out: &std::process::Output) -> Option<i32> {
    out.status.code()
}

#[test]
fn ac17_a_clean_run_exits_0() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(SHOP)]);
    assert_eq!(code(&out), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_b_failed_test_exits_1() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(MISSING)]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_c_error_beats_failure_and_bail_stops_at_the_failure() {
    let fx = Shop::new();
    let out = fx.run(&[&fx.path(BROKEN)]);
    assert_eq!(code(&out), Some(2), "stderr: {}", stderr(&out));
    let out = fx.run(&[&fx.path(BROKEN), "--bail"]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
}

#[cfg(unix)]
#[test]
fn ac17_d_interrupt_exits_130() {
    let fx = Shop::new();
    let (out, after) = fx.interrupted(&["run", &fx.path(SLOW)]);
    assert_eq!(code(&out), Some(130), "stderr: {}", stderr(&out));
    assert!(after.as_secs_f64() < 2.0, "{after:?}");
}

#[test]
fn ac17_e_untrusted_run_without_tests_exits_0() {
    let fx = Shop::new();
    let clone = fx.untrusted_copy();
    let out = fx.run(&[&clone.join(SHOP).to_string_lossy()]);
    assert_eq!(code(&out), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn ac17_f_unwritable_report_exits_2() {
    let fx = Shop::new();
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("r.json");
    let out = fx.run(&[
        &fx.path(SHOP),
        "--reporter-json-export",
        &target.to_string_lossy(),
    ]);
    assert_eq!(code(&out), Some(2), "stderr: {}", stderr(&out));
    assert!(stderr(&out).contains("error[cli.io]"), "{}", stderr(&out));
}

#[test]
fn ac17_g_send_keeps_its_exit_codes() {
    let fx = Shop::new();
    let missing = fx.path(MISSING);
    for extra in [&[][..], &["--format", "json"][..]] {
        let mut args = vec![missing.as_str()];
        args.extend(extra);
        let out = fx.send(&args);
        assert_eq!(code(&out), Some(0), "{extra:?}: {}", stderr(&out));
    }
    let out = fx.send(&[&fx.path(DOWN)]);
    assert_eq!(code(&out), Some(1), "stderr: {}", stderr(&out));
}
