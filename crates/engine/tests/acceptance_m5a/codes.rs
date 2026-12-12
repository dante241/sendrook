//! New codes and strings: every script/trust code is registered with an en + vi message
//! (AC-24.a), every new UI key exists in en and vi and the touched Fluent files carry no
//! em dash (AC-24.b).

use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

const NEW_ERRORS: [&str; 5] = [
    "script.error",
    "script.timeout",
    "script.memory",
    "script.cancelled",
    "workspace.trust_required",
];

const NEW_WARNINGS: [&str; 8] = [
    "script.error",
    "script.timeout",
    "script.memory",
    "script.no_environment",
    "script.skipped_untrusted",
    "script.body_truncated",
    "script.logs_truncated",
    "workspace.script_kept",
];

/// New UI keys per Fluent file.
const NEW_KEYS: &[(&str, &[&str])] = &[
    (
        "editor.ftl",
        &[
            "editor-tab-scripts",
            "scripts-kind-pre",
            "scripts-kind-post",
            "scripts-caption",
        ],
    ),
    ("config.ftl", &["config-scripts"]),
    (
        "viewer.ftl",
        &[
            "viewer-section-tests",
            "tests-col-test",
            "tests-col-source",
            "tests-col-time",
            "tests-source-script",
            "tests-source-assertion",
            "tests-empty",
            "tests-skipped",
            "tests-time",
        ],
    ),
    (
        "console.ftl",
        &["console-kind-scripts", "console-script-tag"],
    ),
    (
        "trust.ftl",
        &[
            "trust-title",
            "trust-body",
            "trust-hint",
            "trust-action-trust",
            "trust-action-deny",
            "trust-action-review",
            "trust-state-trusted",
            "trust-state-untrusted",
            "trust-explain",
            "trust-revoke",
            "trust-open",
        ],
    ),
    ("workspace.ftl", &["workspace-not-trusted"]),
    (
        "workspaces.ftl",
        &["workspaces-untrusted-badge", "workspaces-trust-group"],
    ),
    ("cli.ftl", &["cli-test-pass", "cli-test-fail"]),
];

fn locale(lang: &str, file: &str) -> String {
    let path: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("locales")
        .join(lang)
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Message ids defined in an `.ftl` text (`id = …` at the start of a line).
fn ftl_ids(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| l.split_once('=').map(|(id, _)| id.trim()))
        .collect()
}

#[test]
fn ac24_a_new_codes_registered_with_en_and_vi_messages() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let text = locale(lang, "errors.ftl");
        let ids = ftl_ids(&text);
        let missing: Vec<String> = NEW_ERRORS
            .iter()
            .chain(NEW_WARNINGS.iter())
            .map(|c| c.replace('.', "-"))
            .filter(|k| !ids.contains(&k.as_str()))
            .collect();
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
    let en = locale("en", "errors.ftl");
    assert!(
        en.lines().any(|l| l.trim()
            == "script-timeout = Script timed out after { $limit_ms } ms in { $location }"),
        "en script-timeout message"
    );
}

#[test]
fn ac24_b_new_ui_keys_in_en_and_vi_without_em_dash() {
    for (file, keys) in NEW_KEYS {
        for lang in ["en", "vi"] {
            let text = locale(lang, file);
            let ids = ftl_ids(&text);
            let missing: Vec<&str> = keys.iter().copied().filter(|k| !ids.contains(k)).collect();
            assert!(missing.is_empty(), "{lang}/{file} lacks {missing:?}");
            assert!(!text.contains('\u{2014}'), "{lang}/{file} has an em dash");
        }
    }
}
