//! New error codes: registry, `en`/`vi` messages in `errors.ftl`, structured args
//! (AC-20.a); key parity of the new Fluent files (AC-20.b).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError};

const NEW_ERRORS: [(&str, &[&str]); 7] = [
    ("load.busy", &[]),
    ("load.no_report", &[]),
    ("monitor.schedule_invalid", &["value"]),
    (
        "monitor.failed",
        &["target", "environment", "cause", "streak"],
    ),
    ("saved.name_required", &[]),
    ("saved.not_found", &["id"]),
    ("run_history.not_found", &["id"]),
];

fn ftl(lang: &str, file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `(id, line)` of every message of a Fluent file.
fn messages(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#']))
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, _)| (k.trim().to_string(), l.to_string()))
        })
        .collect()
}

#[test]
fn ac20_a_new_codes_registered_with_messages_and_args() {
    for lang in ["en", "vi"] {
        let text = ftl(lang, "errors.ftl");
        let ids: BTreeSet<String> = messages(&text).into_iter().map(|(k, _)| k).collect();
        for (code, args) in NEW_ERRORS {
            assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
            let key = code.replace('.', "-");
            assert!(ids.contains(&key), "{lang}/errors.ftl lacks {key}");
            let line = text.lines().find(|l| l.starts_with(&format!("{key} ")));
            for arg in args {
                assert!(
                    text.contains(&format!("${arg}")),
                    "{lang}/errors.ftl {key} never uses ${arg}: {line:?}"
                );
            }
        }
    }
    type Case = (EngineError, &'static str, Vec<(&'static str, String)>);
    let s = String::from;
    let cases: Vec<Case> = vec![
        (EngineError::LoadBusy, "load.busy", vec![]),
        (EngineError::LoadNoReport, "load.no_report", vec![]),
        (
            EngineError::ScheduleInvalid {
                value: s("0 2 * *"),
            },
            "monitor.schedule_invalid",
            vec![("value", s("0 2 * *"))],
        ),
        (
            EngineError::MonitorFailed {
                target: s("Auth › Me"),
                environment: s("Production"),
                cause: s("500"),
                streak: s("3"),
            },
            "monitor.failed",
            vec![
                ("cause", s("500")),
                ("environment", s("Production")),
                ("streak", s("3")),
                ("target", s("Auth › Me")),
            ],
        ),
        (
            EngineError::SavedNameRequired,
            "saved.name_required",
            vec![],
        ),
        (
            EngineError::SavedNotFound { id: s("x1") },
            "saved.not_found",
            vec![("id", s("x1"))],
        ),
        (
            EngineError::RunHistoryNotFound { id: s("r1") },
            "run_history.not_found",
            vec![("id", s("r1"))],
        ),
    ];
    for (e, code, args) in cases {
        assert_eq!(e.code(), code);
        let mut got: Vec<(String, String)> = e
            .args()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        got.sort();
        let want: Vec<(String, String)> =
            args.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(got, want, "{code}");
    }
}

#[test]
fn ac20_b_new_fluent_files_have_parity_and_no_em_dash() {
    for file in ["loadtest.ftl", "monitors.ftl"] {
        let en: BTreeSet<String> = messages(&ftl("en", file))
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        let vi: BTreeSet<String> = messages(&ftl("vi", file))
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert!(!en.is_empty(), "en/{file} is empty");
        assert_eq!(en, vi, "{file}: en/vi keys differ");
        for lang in ["en", "vi"] {
            assert!(
                !ftl(lang, file).contains('—'),
                "{lang}/{file} has an em dash"
            );
        }
    }
    for key in [
        "monitor-card-title",
        "monitor-card-show-run",
        "monitor-card-mute",
        "monitor-notify-title",
        "monitor-notify-body",
        "monitor-sheet-drafts-note",
    ] {
        for lang in ["en", "vi"] {
            let ids: Vec<String> = messages(&ftl(lang, "monitors.ftl"))
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            assert!(
                ids.contains(&key.to_string()),
                "{lang}/monitors.ftl lacks {key}"
            );
        }
    }
    let title = |lang| {
        messages(&ftl(lang, "monitors.ftl"))
            .into_iter()
            .find(|(k, _)| k == "monitor-card-title")
            .map(|(_, l)| l)
    };
    assert_ne!(title("en"), title("vi"));
    for (file, key) in [
        ("palette.ftl", "palette-cmd-load-test"),
        ("palette.ftl", "palette-cmd-monitors"),
        ("sidebar.ftl", "sidebar-load-test"),
        ("menu.ftl", "menu-request-load-test"),
    ] {
        for lang in ["en", "vi"] {
            let lines = messages(&ftl(lang, file));
            let line = lines.iter().find(|(k, _)| k == key);
            let (_, line) = line.unwrap_or_else(|| panic!("{lang}/{file} lacks {key}"));
            assert!(!line.contains('—'), "{lang}/{file} {key} has an em dash");
        }
    }
}
