//! Cron and interval schedules: validation and the next fire time, through `sendrook_engine::schedule`.

use chrono::{FixedOffset, TimeZone, Utc};
use sendrook_engine::EngineError;
use sendrook_engine::schedule::{MAX_INTERVAL_MINUTES, next_fire_in, validate};
use sendrook_model::Schedule;

/// Unix ms of `day`-01-2026 `h:m` in `tz`.
fn at<Tz: TimeZone>(tz: &Tz, day: u32, h: u32, m: u32) -> u64 {
    tz.with_ymd_and_hms(2026, 1, day, h, m, 0)
        .unwrap()
        .timestamp_millis() as u64
}

fn cron(expr: &str) -> Schedule {
    Schedule::Cron { expr: expr.into() }
}

fn every(minutes: u32) -> Schedule {
    Schedule::Interval { minutes }
}

fn assert_invalid(s: &Schedule, value: &str) {
    match validate(s) {
        Err(EngineError::ScheduleInvalid { value: v }) => assert_eq!(v, value, "{s:?}"),
        other => panic!("validate({s:?}) = {other:?}, want schedule_invalid"),
    }
    match next_fire_in(s, at(&Utc, 10, 1, 0), &Utc) {
        Err(EngineError::ScheduleInvalid { value: v }) => assert_eq!(v, value, "{s:?}"),
        other => panic!("next_fire_in({s:?}) = {other:?}, want schedule_invalid"),
    }
}

#[test]
fn ac03_a_daily_cron_fires_strictly_after() {
    let s = cron("0 2 * * *");
    assert!(validate(&s).is_ok());
    assert_eq!(
        next_fire_in(&s, at(&Utc, 10, 1, 0), &Utc).unwrap(),
        at(&Utc, 10, 2, 0)
    );
    assert_eq!(
        next_fire_in(&s, at(&Utc, 10, 2, 0), &Utc).unwrap(),
        at(&Utc, 11, 2, 0)
    );
}

#[test]
fn ac03_a_cron_fields_read_in_the_given_zone() {
    let tz = FixedOffset::east_opt(7 * 3600).unwrap();
    let s = cron("0 2 * * *");
    assert_eq!(
        next_fire_in(&s, at(&tz, 10, 1, 0), &tz).unwrap(),
        at(&tz, 10, 2, 0)
    );
    assert_eq!(
        next_fire_in(&s, at(&tz, 10, 2, 0), &tz).unwrap(),
        at(&tz, 11, 2, 0)
    );
}

#[test]
fn ac03_b_step_cron_lands_on_a_whole_minute() {
    let s = cron("*/15 * * * *");
    assert!(validate(&s).is_ok());
    let after = at(&Utc, 10, 23, 7) + 30_000;
    let next = next_fire_in(&s, after, &Utc).unwrap();
    assert_eq!(next, at(&Utc, 10, 23, 15));
    assert_eq!(next % 60_000, 0);
    assert_eq!(
        next_fire_in(&s, at(&Utc, 10, 23, 7), &Utc).unwrap(),
        at(&Utc, 10, 23, 15)
    );
}

#[test]
fn ac03_c_interval_adds_its_minutes() {
    assert_eq!(MAX_INTERVAL_MINUTES, 1440);
    assert_eq!(
        next_fire_in(&every(15), at(&Utc, 10, 23, 0), &Utc).unwrap(),
        at(&Utc, 10, 23, 15)
    );
    assert!(validate(&every(1)).is_ok());
    assert!(validate(&every(1440)).is_ok());
    assert_eq!(
        next_fire_in(&every(1440), at(&Utc, 10, 23, 0), &Utc).unwrap(),
        at(&Utc, 11, 23, 0)
    );
}

#[test]
fn ac03_d_malformed_cron_is_rejected_with_its_text() {
    for expr in ["0 2 * *", "61 * * * *", "0 0 2 * * *", "", "abc"] {
        assert_invalid(&cron(expr), expr);
    }
}

#[test]
fn ac03_d_seven_field_cron_is_rejected() {
    assert_invalid(&cron("0 0 2 * * * 2027"), "0 0 2 * * * 2027");
}

#[test]
fn ac03_e_interval_out_of_range_is_rejected() {
    assert_invalid(&every(0), "0");
    assert_invalid(&every(1441), "1441");
}
