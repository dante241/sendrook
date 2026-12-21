//! The check when the app opens: at most once a day, off with the switch, the new
//! version pushed to `main` and kept as the pending update.

use super::{Fx, HOUR_MS, LATEST, NEW, NOTES, now_ms, quiet};

#[test]
fn ac02_a_fresh_data_dir_checks_once_and_tells_main() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let events = h.available();
    h.check_on_launch();
    assert_eq!(fx.hits(LATEST), 1, "{:?}", fx.requests());
    let e = events.wait("update://available", |v| v["version"] == NEW);
    assert_eq!(e["current_version"], h.current_version(), "{e}");
    assert_eq!(e["notes"], NOTES, "{e}");
}

#[test]
fn ac02_b_mark_is_written_during_the_check() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    let start = now_ms();
    h.check_on_launch();
    let end = now_ms();
    let mark = fx.mark().expect("update-check.json with last_check_ms");
    assert!(
        (start..=end).contains(&mark),
        "{mark} not in [{start}, {end}]"
    );
}

#[test]
fn ac02_c_second_launch_within_a_day_makes_no_request() {
    let fx = Fx::with_release(NEW);
    {
        let h = fx.app();
        h.check_on_launch();
    }
    assert_eq!(fx.hits(LATEST), 1);
    let h = fx.app();
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(fx.hits(LATEST), 1, "{:?}", fx.requests());
    assert!(events.all().is_empty(), "{:?}", events.all());
}

#[test]
fn ac02_d_switch_off_makes_no_request_and_keeps_the_mark() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    h.turn_off_checks();
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(fx.requests().len(), 0, "{:?}", fx.requests());
    assert!(!fx.mark_path().exists(), "mark written while switched off");
    assert!(events.all().is_empty());

    let old = now_ms() - 30 * HOUR_MS;
    fx.set_mark(old);
    h.check_on_launch();
    assert_eq!(fx.requests().len(), 0);
    assert_eq!(fx.mark(), Some(old), "mark changed while switched off");
}

#[test]
fn ac02_e_mark_25_hours_old_checks_once() {
    let fx = Fx::with_release(NEW);
    fx.set_mark(now_ms() - 25 * HOUR_MS);
    let h = fx.app();
    h.check_on_launch();
    assert_eq!(fx.hits(LATEST), 1, "{:?}", fx.requests());
}

#[test]
fn ac02_f_same_version_checks_without_event() {
    let fx = Fx::new();
    let h = fx.app();
    fx.release(&h.current_version());
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(fx.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
    assert!(h.update_pending().is_null());
}

#[test]
fn ac02_f_skipped_version_checks_without_event() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    h.skip(NEW);
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(fx.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
}

#[test]
fn ac02_g_server_error_is_silent_and_still_marks() {
    let fx = Fx::new();
    fx.server.set(LATEST, 500, b"boom".to_vec());
    let h = fx.app();
    let events = h.available();
    h.check_on_launch();
    quiet();
    assert_eq!(fx.hits(LATEST), 1);
    assert!(events.all().is_empty(), "{:?}", events.all());
    assert!(fx.mark().is_some(), "mark not written after a failed check");
    assert!(h.update_pending().is_null());

    h.check_on_launch();
    assert_eq!(fx.hits(LATEST), 1, "checked again within a day");
}

#[test]
fn ac02_h_found_version_becomes_pending() {
    let fx = Fx::with_release(NEW);
    let h = fx.app();
    assert!(h.update_pending().is_null(), "pending before any check");
    h.check_on_launch();
    let p = h.update_pending();
    assert_eq!(p["version"], NEW, "{p}");
    assert_eq!(p["current_version"], h.current_version(), "{p}");
    assert_eq!(p["notes"], NOTES, "{p}");
}
