//! The due rule of the update check and its settings, pure: no network, no app.

use sendrook_model::{UPDATE_CHECK_INTERVAL_MS, UpdateSettings, UserSettings};
use serde_json::json;

use super::{HOUR_MS, now_ms};

fn off() -> UpdateSettings {
    UpdateSettings {
        check: false,
        skipped_version: None,
    }
}

#[test]
fn ac01_a_default_checks_and_never_checked_is_due() {
    let d = UpdateSettings::default();
    assert_eq!(
        d,
        UpdateSettings {
            check: true,
            skipped_version: None
        }
    );
    assert!(d.is_default());
    assert!(d.check_due(None, now_ms()));
}

#[test]
fn ac01_b_due_after_exactly_24_hours() {
    assert_eq!(UPDATE_CHECK_INTERVAL_MS, 86_400_000);
    let d = UpdateSettings::default();
    let now = now_ms();
    assert!(!d.check_due(Some(now - 23 * HOUR_MS), now), "23 h ago");
    assert!(
        d.check_due(Some(now - 24 * HOUR_MS), now),
        "exactly 24 h ago"
    );
    assert!(
        !d.check_due(Some(now - UPDATE_CHECK_INTERVAL_MS + 1), now),
        "1 ms short of 24 h"
    );
}

#[test]
fn ac01_c_switched_off_is_never_due() {
    let s = off();
    let now = now_ms();
    assert!(!s.check_due(None, now));
    assert!(!s.check_due(Some(now - 25 * HOUR_MS), now));
    assert!(!s.check_due(Some(now + HOUR_MS), now));
    assert!(!s.is_default());
}

#[test]
fn ac01_d_mark_in_the_future_is_due() {
    let now = now_ms();
    assert!(UpdateSettings::default().check_due(Some(now + HOUR_MS), now));
}

#[test]
fn ac01_e_skipped_version_is_not_offered() {
    let s = UpdateSettings {
        check: true,
        skipped_version: Some("0.2.0".into()),
    };
    assert!(!s.offers("0.2.0"));
    assert!(s.offers("0.2.1"));
    let d = UpdateSettings::default();
    for v in ["0.2.0", "0.2.1", "9.9.9"] {
        assert!(d.offers(v), "{v}");
    }
}

#[test]
fn ac01_f_missing_updates_key_is_default_and_default_is_not_written() {
    let s: UserSettings = serde_json::from_value(json!({ "language": "en" })).unwrap();
    assert_eq!(s.updates, UpdateSettings::default());
    let written = serde_json::to_value(&s).unwrap();
    assert!(written.get("updates").is_none(), "{written}");
}

#[test]
fn ac01_f_updates_round_trip_and_unknown_keys_kept() {
    let input = json!({
        "updates": { "check": false, "skipped_version": "0.2.0" },
        "zz_from_the_future": { "a": 1 },
    });
    let s: UserSettings = serde_json::from_value(input).unwrap();
    assert_eq!(
        s.updates,
        UpdateSettings {
            check: false,
            skipped_version: Some("0.2.0".into())
        }
    );
    let out = serde_json::to_value(&s).unwrap();
    assert_eq!(
        out["updates"],
        json!({ "check": false, "skipped_version": "0.2.0" })
    );
    assert_eq!(out["zz_from_the_future"], json!({ "a": 1 }), "{out}");
    let again: UserSettings = serde_json::from_value(out.clone()).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), out);
}

#[test]
fn ac01_f_partial_updates_object_fills_defaults() {
    let s: UserSettings =
        serde_json::from_value(json!({ "updates": { "skipped_version": "1.0.0" } })).unwrap();
    assert!(s.updates.check, "check defaults to true");
    assert_eq!(s.updates.skipped_version.as_deref(), Some("1.0.0"));
}
