//! Update-check settings: the pure due/offer rules and their place in `UserSettings`.

use sendrook_model::{UPDATE_CHECK_INTERVAL_MS, UpdateSettings, UserSettings};
use serde_json::json;

const HOUR_MS: i64 = 3_600_000;
const NOW: i64 = 1_766_300_000_000;

#[test]
fn ac01_a_default_checks_and_skips_nothing() {
    let s = UpdateSettings::default();
    assert!(s.check);
    assert_eq!(s.skipped_version, None);
    assert_eq!(
        s,
        UpdateSettings {
            check: true,
            skipped_version: None
        }
    );
    assert!(s.is_default());
}

#[test]
fn ac01_a_never_checked_is_due() {
    assert!(UpdateSettings::default().check_due(None, NOW));
}

#[test]
fn ac01_b_interval_is_24_hours() {
    assert_eq!(UPDATE_CHECK_INTERVAL_MS, 86_400_000);
    assert_eq!(UPDATE_CHECK_INTERVAL_MS, 24 * HOUR_MS);
}

#[test]
fn ac01_b_checked_23h_ago_is_not_due() {
    assert!(!UpdateSettings::default().check_due(Some(NOW - 23 * HOUR_MS), NOW));
}

#[test]
fn ac01_b_checked_exactly_24h_ago_is_due() {
    let s = UpdateSettings::default();
    assert!(s.check_due(Some(NOW - 24 * HOUR_MS), NOW));
    assert!(!s.check_due(Some(NOW - 24 * HOUR_MS + 1), NOW));
    assert!(s.check_due(Some(NOW - 25 * HOUR_MS), NOW));
}

#[test]
fn ac01_c_switch_off_is_never_due() {
    let s = UpdateSettings {
        check: false,
        skipped_version: None,
    };
    assert!(!s.check_due(None, NOW));
    assert!(!s.check_due(Some(NOW - 25 * HOUR_MS), NOW));
    assert!(!s.check_due(Some(NOW + HOUR_MS), NOW));
    assert!(!s.is_default());
}

#[test]
fn ac01_d_last_check_in_the_future_is_due() {
    assert!(UpdateSettings::default().check_due(Some(NOW + HOUR_MS), NOW));
}

#[test]
fn ac01_e_skipped_version_is_not_offered_but_newer_is() {
    let s = UpdateSettings {
        check: true,
        skipped_version: Some("0.2.0".into()),
    };
    assert!(!s.offers("0.2.0"));
    assert!(s.offers("0.2.1"));
    assert!(!s.is_default());
}

#[test]
fn ac01_e_nothing_skipped_offers_every_version() {
    let s = UpdateSettings::default();
    assert!(s.offers("0.2.0"));
    assert!(s.offers("0.2.1"));
    assert!(s.offers("1.0.0"));
}

#[test]
fn ac01_f_old_settings_without_updates_key_read_default() {
    let s: UserSettings =
        serde_json::from_value(json!({ "language": "en" })).expect("old settings parse");
    assert_eq!(s.updates, UpdateSettings::default());
    assert!(s.updates.check);
}

#[test]
fn ac01_f_default_does_not_write_updates_key() {
    let v = serde_json::to_value(UserSettings::default()).expect("serialize");
    assert!(v.get("updates").is_none(), "unexpected updates key: {v}");
}

#[test]
fn ac01_f_updates_round_trip_and_unknown_keys_kept() {
    let input = json!({
        "updates": { "check": false, "skipped_version": "0.2.0" },
        "future_key": { "a": 1 }
    });
    let s: UserSettings = serde_json::from_value(input).expect("parse");
    assert_eq!(
        s.updates,
        UpdateSettings {
            check: false,
            skipped_version: Some("0.2.0".into())
        }
    );
    assert_eq!(s.extra.get("future_key"), Some(&json!({ "a": 1 })));

    let out = serde_json::to_value(&s).expect("serialize");
    assert_eq!(
        out["updates"],
        json!({ "check": false, "skipped_version": "0.2.0" })
    );
    assert_eq!(out["future_key"], json!({ "a": 1 }));
    let back: UserSettings = serde_json::from_value(out).expect("reparse");
    assert_eq!(back, s);
}

#[test]
fn ac01_f_partial_updates_object_fills_defaults() {
    let s: UserSettings =
        serde_json::from_value(json!({ "updates": { "skipped_version": "0.2.0" } }))
            .expect("parse");
    assert!(s.updates.check);
    assert_eq!(s.updates.skipped_version.as_deref(), Some("0.2.0"));
}
