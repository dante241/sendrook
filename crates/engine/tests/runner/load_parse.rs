//! `load::parse_duration` and `load::parse_error_rate`.
//!
//! Clause map:
//! - AC-03.a: durations in ms, bare numbers are seconds, units combine in descending order
//! - AC-03.b: empty, zero, unknown unit, no number, not descending, repeated unit,
//!   negative and overflow give `load.duration_invalid {value}`
//! - AC-03.c: error rates with or without `%` as a percentage
//! - AC-03.d: out of range or not a number gives `load.threshold_invalid {value}`

use sendrook_engine::EngineError;
use sendrook_engine::load::{parse_duration, parse_error_rate};

fn assert_invalid(err: EngineError, code: &str, value: &str) {
    assert_eq!(err.code(), code, "{value:?}");
    assert_eq!(
        err.args().get("value").map(String::as_str),
        Some(value),
        "{value:?}"
    );
}

#[test]
fn ac03_a_durations_in_milliseconds() {
    for (text, ms) in [
        ("30s", 30_000),
        ("2m", 120_000),
        ("1m30s", 90_000),
        ("250ms", 250),
        ("45", 45_000),
        ("1h", 3_600_000),
        ("1h2m3s", 3_723_000),
    ] {
        assert_eq!(parse_duration(text).unwrap(), ms, "{text:?}");
    }
}

#[test]
fn ac03_b_bad_durations_are_duration_invalid() {
    for text in [
        "",
        "0",
        "0s",
        "1x",
        "s",
        "30s1m",
        "1m1m",
        "-5s",
        "99999999999999999999h",
    ] {
        let err = parse_duration(text).unwrap_err();
        assert_invalid(err, "load.duration_invalid", text);
    }
}

#[test]
fn ac03_c_error_rates_as_percent() {
    for (text, pct) in [
        ("1", 1.0),
        ("1%", 1.0),
        ("0.5", 0.5),
        ("100", 100.0),
        ("0", 0.0),
    ] {
        assert_eq!(parse_error_rate(text).unwrap(), pct, "{text:?}");
    }
}

#[test]
fn ac03_d_bad_error_rates_are_threshold_invalid() {
    for text in ["101", "101%", "-1", "abc", "", "1%%"] {
        let err = parse_error_rate(text).unwrap_err();
        assert_invalid(err, "load.threshold_invalid", text);
    }
}
