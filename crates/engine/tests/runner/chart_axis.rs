//! `chart::axis`: value and time axes of the load charts.
//!
//! Clause map:
//! - AC-13.a: `y_max` is the smallest {1, 2, 5}·10^k ≥ max, five even `y_ticks`, time ticks
//!   every step with `m:ss` labels
//! - AC-13.b: long durations take a coarser step; a value just over a nice number rounds up
//! - AC-13.c: zero or negative max gives `y_max` 1; zero duration gives one tick `0:00`

use sendrook_engine::chart::axis;
use sendrook_model::ChartAxis;

fn labels(a: &ChartAxis) -> Vec<&str> {
    a.x_ticks.iter().map(|t| t.label.as_str()).collect()
}

fn at_ms(a: &ChartAxis) -> Vec<u64> {
    a.x_ticks.iter().map(|t| t.at_ms).collect()
}

#[test]
fn ac13_a_nice_value_axis_and_half_minute_ticks() {
    let a = axis(183.0, 120_000);
    assert_eq!(a.y_max, 200.0);
    assert_eq!(a.y_ticks, vec![0.0, 50.0, 100.0, 150.0, 200.0]);
    assert_eq!(at_ms(&a), vec![0, 30_000, 60_000, 90_000, 120_000]);
    assert_eq!(labels(&a), ["0:00", "0:30", "1:00", "1:30", "2:00"]);
}

#[test]
fn ac13_b_ten_minutes_ticks_every_two_minutes() {
    let a = axis(1000.0, 600_000);
    assert_eq!(a.y_max, 1000.0);
    assert_eq!(
        labels(&a),
        ["0:00", "2:00", "4:00", "6:00", "8:00", "10:00"]
    );
}

#[test]
fn ac13_b_just_over_a_nice_value_rounds_up() {
    let a = axis(1001.0, 30_000);
    assert_eq!(a.y_max, 2000.0);
    assert_eq!(labels(&a), ["0:00", "0:10", "0:20", "0:30"]);
}

#[test]
fn ac13_c_zero_max_and_zero_duration() {
    let a = axis(0.0, 0);
    assert_eq!(a.y_max, 1.0);
    assert_eq!(a.y_ticks, vec![0.0, 0.25, 0.5, 0.75, 1.0]);
    assert_eq!(at_ms(&a), vec![0]);
    assert_eq!(labels(&a), ["0:00"]);
}

#[test]
fn ac13_c_small_value_and_short_duration() {
    let a = axis(4.2, 2000);
    assert_eq!(a.y_max, 5.0);
    assert_eq!(labels(&a), ["0:00", "0:01", "0:02"]);
}

#[test]
fn ac13_c_negative_max_gives_one() {
    assert_eq!(axis(-3.0, 1000).y_max, 1.0);
}
