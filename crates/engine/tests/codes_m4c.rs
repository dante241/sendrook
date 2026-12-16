//! Codes for Bruno/HAR/Swagger import and HAR/OpenAPI export are registered and
//! translated in `en` + `vi`; `export.field_dropped` names the export format.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};
use sendrook_import::export::postman::export;
use sendrook_model::{Collection, from_yaml};

#[path = "codes_m4c/m7a.rs"]
mod m7a;
#[path = "codes_m4c/m7b.rs"]
mod m7b;
#[path = "codes_m4c/m8a.rs"]
mod m8a;
#[path = "codes_m4c/m8b.rs"]
mod m8b;
#[path = "codes_m4c/m9a.rs"]
mod m9a;
#[path = "codes_m4c/m9b.rs"]
mod m9b;

const NEW_ERROR_CODES: &[&str] = &["import.bru_syntax"];

const NEW_WARNING_CODES: &[&str] = &[
    "import.block_kept",
    "import.bruno_secret_empty",
    "import.file_skipped",
    "import.credential_masked",
    "import.har_pseudo_headers",
    "import.har_file_part",
    "import.swagger_form_file",
    "export.duplicate_operation",
    "export.file_content_skipped",
];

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

/// The full text of message `id` in `source`, including its indented lines.
fn message(source: &str, id: &str) -> String {
    let mut lines = source.lines().skip_while(|line| {
        line.split_once('=')
            .is_none_or(|(key, _)| key.trim() != id || line.starts_with(' '))
    });
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("{id} missing"))
        .to_owned();
    lines
        .take_while(|line| line.starts_with(' '))
        .fold(first, |text, line| format!("{text}\n{line}"))
}

#[test]
fn new_codes_are_registered() {
    for code in NEW_ERROR_CODES {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNING_CODES {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
    }
}

#[test]
fn new_codes_have_keys_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        let mut lacking = missing(NEW_ERROR_CODES, &source);
        lacking.extend(missing(NEW_WARNING_CODES, &source));
        assert!(
            lacking.is_empty(),
            "{lang}/errors.ftl lacks keys for {lacking:?}"
        );
    }
}

#[test]
fn a_new_code_key_removed_from_vi_is_reported_by_code() {
    let vi: String = errors_ftl("vi")
        .lines()
        .filter(|line| !line.starts_with("import-har_pseudo_headers"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        missing(NEW_WARNING_CODES, &vi),
        ["import.har_pseudo_headers"]
    );
}

#[test]
fn field_dropped_message_selects_on_format() {
    for lang in ["en", "vi"] {
        let text = message(&errors_ftl(lang), "export-field_dropped");
        assert!(text.contains("$format"), "{lang}: {text}");
        for variant in ["[postman]", "[har]", "[openapi3]"] {
            assert!(text.contains(variant), "{lang} lacks {variant}: {text}");
        }
        assert!(!text.contains("Postman v2.1"), "{lang}: {text}");
    }
}

#[test]
fn postman_field_dropped_names_postman_format() {
    // Postman v2.1 has no place for collection headers.
    let collection: Collection = from_yaml(
        "id: \"00000000000000000000000001\"\nname: Shop\nheaders:\n  - key: X-Trace\n    value: \"1\"\n",
    )
    .unwrap();
    let exported = export(&collection, &[]);
    let dropped: Vec<_> = exported
        .warnings
        .iter()
        .filter(|w| w.code == "export.field_dropped")
        .collect();
    assert!(!dropped.is_empty(), "{:?}", exported.warnings);
    for w in dropped {
        assert!(w.args.contains_key("location"), "{w:?}");
        assert_eq!(w.args.get("format").map(String::as_str), Some("postman"));
    }
}
