// Codes, variant fields, arg names, Fluent keys and the en card title are what the UI and the
// notification read, so they stay fixed.
//! Saved load test, monitor and run history error codes, and the monitor alert strings:
//! listed, translated, carrying their args.
//!
//! Clause map:
//! - AC-20.a: seven error codes in `ERROR_CODES`, each with an `en` and a `vi` key in
//!   `errors.ftl` (the code with `.` turned into `-`); each `EngineError` variant has its
//!   code and named args
//! - AC-20.b: `monitors.ftl` (en + vi) has the monitor card and notification keys

use std::collections::BTreeMap;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, EngineError as E};

const M6B_ERRORS: &[&str] = &[
    "load.busy",
    "load.no_report",
    "monitor.schedule_invalid",
    "monitor.failed",
    "saved.name_required",
    "saved.not_found",
    "run_history.not_found",
];

const MONITOR_KEYS: &[&str] = &[
    "monitor-card-title",
    "monitor-card-show-run",
    "monitor-card-mute",
    "monitor-notify-title",
    "monitor-notify-body",
];

/// `(id, value)` of each message of `locales/<lang>/<file>` (identifier at line start, then
/// `=`); indented continuation lines join the value with a space.
fn messages(lang: &str, file: &str) -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if line.starts_with([' ', '\t']) && open {
            let (_, value) = out.last_mut().unwrap();
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let message = line.starts_with(|c: char| c.is_ascii_alphabetic());
        open = match line.split_once('=').filter(|_| message) {
            Some((id, value)) => {
                out.push((id.trim().to_string(), value.trim().to_string()));
                true
            }
            None => false,
        };
    }
    out
}

fn pairs(args: &[(&str, &str)]) -> BTreeMap<String, String> {
    args.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn ac20_a_codes_are_listed_with_en_and_vi_keys() {
    let absent: Vec<&str> = M6B_ERRORS
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "ERROR_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let ids: Vec<String> = messages(lang, "errors.ftl")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let gaps: Vec<&str> = M6B_ERRORS
            .iter()
            .copied()
            .filter(|code| !ids.contains(&code.replace('.', "-")))
            .collect();
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

#[test]
fn ac20_a_errors_have_their_code_and_args() {
    let cases = [
        (E::LoadBusy, "load.busy", pairs(&[])),
        (E::LoadNoReport, "load.no_report", pairs(&[])),
        (
            E::ScheduleInvalid {
                value: "0 0 2 * * *".into(),
            },
            "monitor.schedule_invalid",
            pairs(&[("value", "0 0 2 * * *")]),
        ),
        (
            E::MonitorFailed {
                target: "Auth › Me".into(),
                environment: "Production".into(),
                cause: "500".into(),
                streak: "3".into(),
            },
            "monitor.failed",
            pairs(&[
                ("target", "Auth › Me"),
                ("environment", "Production"),
                ("cause", "500"),
                ("streak", "3"),
            ]),
        ),
        (E::SavedNameRequired, "saved.name_required", pairs(&[])),
        (
            E::SavedNotFound { id: "01J0".into() },
            "saved.not_found",
            pairs(&[("id", "01J0")]),
        ),
        (
            E::RunHistoryNotFound { id: "01J1".into() },
            "run_history.not_found",
            pairs(&[("id", "01J1")]),
        ),
    ];
    for (error, code, args) in cases {
        assert_eq!(error.code(), code, "{error:?}");
        assert_eq!(error.args(), args, "{code}");
    }
}

#[test]
fn ac20_b_monitors_ftl_has_card_and_notify_keys() {
    for lang in ["en", "vi"] {
        let msgs = messages(lang, "monitors.ftl");
        let value = |key: &str| {
            msgs.iter()
                .find(|(id, _)| id == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| panic!("{lang}/monitors.ftl lacks {key}"))
        };
        for key in MONITOR_KEYS {
            assert!(!value(key).is_empty(), "{lang}: {key} is empty");
        }
        assert!(value("monitor-card-title").contains("{ $name }"), "{lang}");
        assert!(
            value("monitor-notify-title").contains("{ $name }"),
            "{lang}"
        );
        let body = value("monitor-notify-body");
        for var in [
            "{ $target }",
            "{ $environment }",
            "{ $cause }",
            "{ $streak }",
        ] {
            assert!(
                body.contains(var),
                "{lang}: monitor-notify-body lacks {var}"
            );
        }
        if lang == "en" {
            assert_eq!(value("monitor-card-title"), "Monitor failed: { $name }");
        }
    }
}
