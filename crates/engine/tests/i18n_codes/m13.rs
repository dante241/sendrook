//! Updater error codes, checked inside the existing `i18n_codes` binary.
//!
//! Checks:
//! - the four `update.*` codes are in `ERROR_CODES` once and never in `WARNING_CODES`
//! - every updater variant answers its code and exactly its args (`detail`)
//! - en and vi each have a non-empty key without em dash; a code with `reason`
//!   shows it as `{ $reason }`

use std::collections::BTreeSet;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::{errors_ftl, sentence, variables};

/// Updater error codes and the args each one carries.
const UPDATE_CODES: &[(&str, &[&str])] = &[
    ("update.check_failed", &["reason"]),
    ("update.not_pending", &[]),
    ("update.install_failed", &["reason"]),
    ("update.signature_invalid", &[]),
];

/// A variant with sample fields, its code and the args it must answer.
type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);

fn update_errors() -> Vec<Case> {
    use sendrook_engine::EngineError as E;
    vec![
        (
            E::UpdateCheckFailed {
                reason: "connection refused".into(),
            },
            "update.check_failed",
            vec![("reason", "connection refused")],
        ),
        (E::UpdateNotPending, "update.not_pending", vec![]),
        (
            E::UpdateInstallFailed {
                reason: "disk full".into(),
            },
            "update.install_failed",
            vec![("reason", "disk full")],
        ),
        (
            E::UpdateSignatureInvalid,
            "update.signature_invalid",
            vec![],
        ),
    ]
}

fn stated(code: &str) -> &'static [&'static str] {
    UPDATE_CODES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, names)| *names)
        .unwrap_or_else(|| panic!("unexpected code {code}"))
}

#[test]
fn ac04_e_update_codes_are_listed_once_as_errors() {
    for (code, _) in UPDATE_CODES {
        let times = ERROR_CODES.iter().filter(|c| *c == code).count();
        assert_eq!(times, 1, "ERROR_CODES lists {code} {times} times");
        assert!(!WARNING_CODES.contains(code), "{code} is a warning");
    }
}

#[test]
fn ac04_e_every_update_variant_has_its_code_and_detail() {
    let mut seen = BTreeSet::new();
    for (error, code, expected) in update_errors() {
        assert_eq!(error.code(), code);
        assert!(seen.insert(code), "{code} returned twice");
        let args = error.args();
        assert_eq!(
            args.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            stated(code).iter().copied().collect::<BTreeSet<_>>(),
            "{code} args"
        );
        for (key, value) in expected {
            assert_eq!(
                args.get(key).map(String::as_str),
                Some(value),
                "{code} {key}: {args:?}"
            );
        }
    }
    assert_eq!(seen.len(), UPDATE_CODES.len());
}

#[test]
fn ac04_e_update_keys_are_filled_in_en_and_vi_and_show_the_reason() {
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        for (code, names) in UPDATE_CODES {
            let line = sentence(&source, code);
            assert!(!line.is_empty(), "{lang} {code} is empty");
            assert!(!line.contains('—'), "{lang} {code} has em dash: {line}");
            let used: BTreeSet<&str> = names.iter().copied().collect();
            assert_eq!(variables(line), used, "{lang} {code} variables: {line}");
            if names.contains(&"reason") {
                assert!(
                    line.contains("{ $reason }"),
                    "{lang} {code} does not show {{ $reason }}: {line}"
                );
            }
        }
    }
}
