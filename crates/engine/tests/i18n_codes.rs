//! Every error code and warning code has a translation key (the code with `.`
//! turned into `-`) in both `locales/en/errors.ftl` and `locales/vi/errors.ftl`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

fn errors_ftl(lang: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(path).unwrap()
}

/// Message ids defined in `source` (an identifier at the start of a line, then `=`).
fn ids(source: &str) -> BTreeSet<&str> {
    source
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('='))
        .map(|(id, _)| id.trim())
        .collect()
}

/// Codes of `codes` without a key in `source`.
fn missing<'c>(codes: &[&'c str], source: &str) -> Vec<&'c str> {
    let ids = ids(source);
    codes
        .iter()
        .copied()
        .filter(|code| !ids.contains(code.replace('.', "-").as_str()))
        .collect()
}

#[test]
fn every_error_code_has_a_key_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let missing = missing(ERROR_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn every_warning_code_has_a_key_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let missing = missing(WARNING_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn a_warning_key_removed_from_vi_is_reported_by_code() {
    let vi: String = errors_ftl("vi")
        .lines()
        .filter(|line| !line.starts_with("request-path_param_empty"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(missing(WARNING_CODES, &vi), ["request.path_param_empty"]);
}
