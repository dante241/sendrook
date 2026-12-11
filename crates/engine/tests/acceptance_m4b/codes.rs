//! AC-20.a, AC-20.c: every new error / warning code is registered and has an `en` + `vi`
//! message (`.` → `-`) in `locales/<lang>/errors.ftl`; a missing key is reported by name.

use std::path::{Path, PathBuf};

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

const NEW_ERRORS: [&str; 9] = [
    "history.unavailable",
    "history.too_new",
    "history.io",
    "history.not_found",
    "history.parent_missing",
    "response.history_missing",
    "settings.invalid_history_limit",
    "settings.invalid_data_dir",
    "settings.data_dir_unsaved",
];

const NEW_WARNINGS: [&str; 5] = [
    "history.write_failed",
    "history.masked_fields",
    "settings.data_dir_copy_failed",
    "settings.data_dir_cleanup_failed",
    "settings.data_dir_unavailable",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

/// Fluent keys among `codes` that `ftl` lacks.
fn missing_keys(ftl: &str, codes: &[&str]) -> Vec<String> {
    let ids: Vec<&str> = ftl
        .lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| l.split_once('=').map(|(id, _)| id.trim()))
        .collect();
    codes
        .iter()
        .map(|c| c.replace('.', "-"))
        .filter(|k| !ids.contains(&k.as_str()))
        .collect()
}

fn all_new() -> Vec<&'static str> {
    NEW_ERRORS
        .iter()
        .chain(NEW_WARNINGS.iter())
        .copied()
        .collect()
}

#[test]
fn ac20_a_new_codes_are_registered() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
}

#[test]
fn ac20_a_new_codes_have_en_and_vi_messages() {
    for lang in ["en", "vi"] {
        let path = repo_root().join("locales").join(lang).join("errors.ftl");
        let text = std::fs::read_to_string(&path).unwrap();
        let missing = missing_keys(&text, &all_new());
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
}

#[test]
fn ac20_c_a_missing_vi_key_is_named() {
    let path = repo_root().join("locales/vi/errors.ftl");
    let text = std::fs::read_to_string(&path).unwrap();
    let without: String = text
        .lines()
        .filter(|l| !l.starts_with("history-not_found"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        missing_keys(&without, &all_new()),
        vec!["history-not_found".to_string()]
    );
}
