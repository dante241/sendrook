//! Load-test and report error/warning codes: listed, translated, carrying their args.
//!
//! Clause map:
//! - AC-28.a: five error codes in `ERROR_CODES`, two warnings in `WARNING_CODES`, each with
//!   an `en` and a `vi` key in `errors.ftl` (the code with `.` turned into `-`)
//! - AC-28.b: each `EngineError` variant has its code and named args

use std::collections::BTreeMap;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, EngineError as E, WARNING_CODES};

const LOAD_ERRORS: &[&str] = &[
    "load.invalid",
    "load.cap_exceeded",
    "load.duration_invalid",
    "load.threshold_invalid",
    "report.unsupported",
];

const LOAD_WARNINGS: &[&str] = &["load.remote_target", "load.scripts_skipped"];

/// Message ids of `locales/<lang>/errors.ftl` (identifier at line start, then `=`).
fn keys(lang: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('='))
        .map(|(id, _)| id.trim().to_string())
        .collect()
}

fn pairs(args: &[(&str, &str)]) -> BTreeMap<String, String> {
    args.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn ac28_a_load_codes_are_listed_with_en_and_vi_keys() {
    let absent: Vec<&str> = LOAD_ERRORS
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .chain(
            LOAD_WARNINGS
                .iter()
                .copied()
                .filter(|code| !WARNING_CODES.contains(code)),
        )
        .collect();
    assert!(
        absent.is_empty(),
        "ERROR_CODES/WARNING_CODES lack {absent:?}"
    );
    for lang in ["en", "vi"] {
        let ids = keys(lang);
        let gaps: Vec<&str> = LOAD_ERRORS
            .iter()
            .chain(LOAD_WARNINGS)
            .copied()
            .filter(|code| !ids.contains(&code.replace('.', "-")))
            .collect();
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

#[test]
fn ac28_b_load_errors_have_their_code_and_args() {
    let cases = [
        (
            E::LoadCapExceeded {
                field: "vus".into(),
                max: "100".into(),
            },
            "load.cap_exceeded",
            pairs(&[("field", "vus"), ("max", "100")]),
        ),
        (
            E::LoadInvalid {
                field: "rps".into(),
            },
            "load.invalid",
            pairs(&[("field", "rps")]),
        ),
        (
            E::LoadDurationInvalid { value: "2x".into() },
            "load.duration_invalid",
            pairs(&[("value", "2x")]),
        ),
        (
            E::LoadThresholdInvalid {
                value: "150%".into(),
            },
            "load.threshold_invalid",
            pairs(&[("value", "150%")]),
        ),
        (
            E::ReportUnsupported {
                kind: "junit".into(),
            },
            "report.unsupported",
            pairs(&[("kind", "junit")]),
        ),
    ];
    for (error, code, args) in cases {
        assert_eq!(error.code(), code, "{error:?}");
        assert_eq!(error.args(), args, "{code}");
    }
}
