//! `schedule::validate` / `next_fire_in` in UTC+7 (AC-03.a–e).

use sendrook_model::Schedule;
use sendrook_monitor as schedule;

use super::support::*;

fn cron(expr: &str) -> Schedule {
    Schedule::Cron { expr: expr.into() }
}

fn next(s: &Schedule, after: u64) -> u64 {
    schedule::next_fire_in(s, after, &tz()).expect("next fire")
}

#[test]
fn ac03_a_cron_next_is_strictly_after() {
    assert_eq!(t(1, 0), 1_797_098_400_000);
    let s = cron("0 2 * * *");
    schedule::validate(&s).unwrap();
    assert_eq!(next(&s, t(1, 0)), t(2, 0));
    assert_eq!(t(2, 0), 1_797_102_000_000);
    assert_eq!(next(&s, t(2, 0)), 1_797_188_400_000);
}

#[test]
fn ac03_b_cron_step_rounds_to_the_minute() {
    let s = cron("*/15 * * * *");
    let at = next(&s, t(23, 7));
    assert_eq!(at, 1_797_178_500_000);
    assert_eq!(at % 60_000, 0);
    let mid = next(&s, t(23, 7) + 30_000);
    assert_eq!(mid, t(23, 15));
    assert_eq!(mid % 60_000, 0);
}

#[test]
fn ac03_c_interval_adds_minutes_within_bounds() {
    let s = Schedule::Interval { minutes: 15 };
    assert_eq!(next(&s, t(23, 0)), t(23, 15));
    assert_eq!(t(23, 15), 1_797_178_500_000);
    for minutes in [1, 15, schedule::MAX_INTERVAL_MINUTES] {
        schedule::validate(&Schedule::Interval { minutes }).unwrap();
    }
    assert_eq!(schedule::MAX_INTERVAL_MINUTES, 1440);
}

#[test]
fn ac03_d_bad_cron_is_schedule_invalid_with_value() {
    for expr in ["0 2 * *", "61 * * * *", "0 0 2 * * *", "", "abc"] {
        let s = cron(expr);
        assert_err(
            &schedule::validate(&s),
            "monitor.schedule_invalid",
            &[("value", expr)],
        );
        assert_err(
            &schedule::next_fire_in(&s, t(1, 0), &tz()),
            "monitor.schedule_invalid",
            &[("value", expr)],
        );
    }
}

#[test]
fn ac03_e_interval_out_of_range_is_schedule_invalid() {
    for (minutes, value) in [(0, "0"), (1441, "1441")] {
        assert_err(
            &schedule::validate(&Schedule::Interval { minutes }),
            "monitor.schedule_invalid",
            &[("value", value)],
        );
    }
}
