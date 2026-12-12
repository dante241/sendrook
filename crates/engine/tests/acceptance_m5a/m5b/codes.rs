//! New run codes with en + vi messages (AC-21.a) and the new CLI keys in en + vi without an
//! em dash (AC-21.b).

use std::fs;

use sendrook_engine::ERROR_CODES;

use super::support::*;

const RUN_CODES: [&str; 8] = [
    "run.data_unsupported",
    "run.data_io",
    "run.data_invalid",
    "run.data_empty",
    "run.folder_not_found",
    "run.request_not_in_target",
    "run.not_a_target",
    "run.iterations_invalid",
];

const CLI_KEYS: [&str; 19] = [
    "cli-run-about",
    "cli-run-path",
    "cli-run-env",
    "cli-run-iterations",
    "cli-run-data",
    "cli-run-delay-request",
    "cli-run-bail",
    "cli-run-folder",
    "cli-run-trust",
    "cli-run-reporter",
    "cli-run-reporter-junit-export",
    "cli-run-reporter-json-export",
    "cli-format",
    "cli-send-trust",
    "cli-run-iteration",
    "cli-run-item",
    "cli-run-item-error",
    "cli-run-summary",
    "cli-run-report-written",
];

fn locale(lang: &str, file: &str) -> String {
    let path = repo_root().join("locales").join(lang).join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The message `id = …` of an `.ftl` text with its indented continuation lines.
fn message(text: &str, id: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| {
        l.split_once('=')
            .is_none_or(|(k, _)| k.trim() != id || l.starts_with([' ', '\t', '#']))
    });
    let first = lines.next()?;
    let rest = lines.take_while(|l| l.starts_with([' ', '\t']));
    Some(
        std::iter::once(first)
            .chain(rest)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[test]
fn ac21_a_run_codes_registered_with_en_and_vi_messages() {
    for code in RUN_CODES {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
        for lang in ["en", "vi"] {
            let key = code.replace('.', "-");
            assert!(
                message(&locale(lang, "errors.ftl"), &key).is_some(),
                "{lang}/errors.ftl lacks {key}"
            );
        }
    }
    let invalid = message(&locale("en", "errors.ftl"), "run-data_invalid").unwrap();
    assert!(
        invalid.contains("{ $path }") && invalid.contains("{ $line }"),
        "{invalid}"
    );
}

#[test]
fn ac21_b_cli_keys_in_en_and_vi_without_em_dash() {
    for lang in ["en", "vi"] {
        let cli = locale(lang, "cli.ftl");
        for key in CLI_KEYS {
            let text = message(&cli, key).unwrap_or_else(|| panic!("{lang}/cli.ftl lacks {key}"));
            assert!(!text.contains('\u{2014}'), "{lang}/{key} has an em dash");
        }
        if lang == "en" {
            let summary = message(&cli, "cli-run-summary").unwrap();
            assert!(summary.contains("->"), "plural selector: {summary}");
        }
        let errors = locale(lang, "errors.ftl");
        for code in RUN_CODES {
            let text = message(&errors, &code.replace('.', "-")).unwrap_or_default();
            assert!(!text.contains('\u{2014}'), "{lang}/{code} has an em dash");
        }
    }
}
