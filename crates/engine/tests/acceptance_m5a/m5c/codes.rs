//! The eleven `assert.*` codes (AC-08.b) and every new code of the phase with en + vi
//! messages (AC-28.a).

use std::fs;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::support::*;

const ASSERT_CODES: [&str; 11] = [
    "assert.mismatch",
    "assert.no_match",
    "assert.header_missing",
    "assert.not_a_number",
    "assert.invalid_regex",
    "assert.schema_invalid",
    "assert.no_operation",
    "assert.spec_unsupported",
    "assert.file",
    "assert.body_too_large",
    "assert.not_json",
];
const RUN_CODES: [&str; 3] = ["run.busy", "run.no_report", "run.report_write"];
const WARNINGS: [&str; 2] = ["import.assertion_kept", "export.assertions_dropped"];

fn errors_ftl(lang: &str) -> String {
    let path = repo_root().join("locales").join(lang).join("errors.ftl");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Whether `text` has a message `id = …`.
fn has_key(text: &str, id: &str) -> bool {
    text.lines().any(|l| {
        !l.starts_with([' ', '\t', '#']) && l.split_once('=').is_some_and(|(k, _)| k.trim() == id)
    })
}

#[track_caller]
fn has_messages(code: &str) {
    let key = code.replace('.', "-");
    for lang in ["en", "vi"] {
        assert!(
            has_key(&errors_ftl(lang), &key),
            "{lang}/errors.ftl lacks {key}"
        );
    }
}

#[test]
fn ac08_b_assert_codes_registered_with_en_and_vi_messages() {
    for code in ASSERT_CODES {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
        has_messages(code);
    }
}

#[test]
fn ac28_a_new_codes_registered_with_en_and_vi_messages() {
    for code in RUN_CODES {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
        has_messages(code);
    }
    for code in WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
        has_messages(code);
    }
    assert_eq!(EngineError::RunBusy.code(), "run.busy");
    assert_eq!(EngineError::RunNoReport.code(), "run.no_report");
    let write = EngineError::RunReportWrite {
        path: "/x/r.xml".into(),
        message: "denied".into(),
    };
    assert_eq!(write.code(), "run.report_write");
    assert_eq!(
        write.args().get("path").map(String::as_str),
        Some("/x/r.xml")
    );
    assert_eq!(
        write.args().get("message").map(String::as_str),
        Some("denied")
    );
    for lang in ["en", "vi"] {
        let text = errors_ftl(lang);
        for code in ASSERT_CODES.iter().chain(&RUN_CODES).chain(&WARNINGS) {
            let key = code.replace('.', "-");
            let line = text
                .lines()
                .find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key))
                .unwrap_or_default();
            assert!(!line.contains('\u{2014}'), "{lang}/{key} has an em dash");
        }
    }
}
