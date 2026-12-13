//! New codes and strings: registries with `en`/`vi` messages (AC-28.a), structured
//! errors (AC-28.b), and key parity without `—` in the files this phase extends (AC-28.c).

use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::support::*;

const NEW_ERRORS: [&str; 5] = [
    "load.invalid",
    "load.cap_exceeded",
    "load.duration_invalid",
    "load.threshold_invalid",
    "report.unsupported",
];
const NEW_WARNINGS: [&str; 2] = ["load.remote_target", "load.scripts_skipped"];

fn ftl(lang: &str, file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `(id, line)` of every message of a Fluent file.
fn message_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#']))
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, _)| (k.trim().to_string(), l.to_string()))
        })
        .collect()
}

#[test]
fn ac28_a_codes_registered_with_en_and_vi_messages() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let ids: Vec<String> = message_lines(&ftl(lang, "errors.ftl"))
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        for code in NEW_ERRORS.iter().chain(&NEW_WARNINGS) {
            let key = code.replace('.', "-");
            assert!(ids.contains(&key), "{lang}/errors.ftl lacks {key}");
        }
    }
}

#[test]
fn ac28_b_errors_carry_code_and_args() {
    let s = |v: &str| v.to_string();
    let cases = [
        (
            EngineError::LoadCapExceeded {
                field: s("vus"),
                max: s("100"),
            },
            "load.cap_exceeded",
            vec![("field", "vus"), ("max", "100")],
        ),
        (
            EngineError::LoadInvalid { field: s("rps") },
            "load.invalid",
            vec![("field", "rps")],
        ),
        (
            EngineError::LoadDurationInvalid { value: s("1x") },
            "load.duration_invalid",
            vec![("value", "1x")],
        ),
        (
            EngineError::LoadThresholdInvalid { value: s("abc") },
            "load.threshold_invalid",
            vec![("value", "abc")],
        ),
        (
            EngineError::ReportUnsupported { kind: s("junit") },
            "report.unsupported",
            vec![("kind", "junit")],
        ),
    ];
    for (e, code, args) in cases {
        assert_err(&Err::<(), _>(e), code, &args);
    }
}

#[test]
fn ac28_c_parity_and_no_em_dash_in_new_keys() {
    for file in ["report.ftl", "cli.ftl", "runner.ftl", "errors.ftl"] {
        let (en, vi) = (
            message_lines(&ftl("en", file)),
            message_lines(&ftl("vi", file)),
        );
        let ids = |m: &[(String, String)]| {
            let mut v: Vec<String> = m.iter().map(|(k, _)| k.clone()).collect();
            v.sort();
            v
        };
        assert_eq!(ids(&en), ids(&vi), "{file}: en and vi keys differ");
        for (id, line) in en.iter().chain(&vi) {
            let new = id.starts_with("report-")
                || id.starts_with("cli-load-")
                || id.starts_with("load-")
                || id == "runner-export-html";
            if new {
                assert!(!line.contains('—'), "{file}: {id} has an em dash");
            }
        }
    }
}
