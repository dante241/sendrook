//! AC-17.a, b, d: the new error/warning codes are registered with en + vi messages
//! (`.` → `-`), `export-field_dropped` names the format through `$format`, and the
//! welcome import hint lists the new formats.

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

use crate::m4c::common::repo_root;

const NEW_ERRORS: [&str; 6] = [
    "import.bru_syntax",
    "import.too_many_files",
    "import.batch_too_large",
    "import.no_sources",
    "import.nothing_selected",
    "import.unknown_item",
];

const NEW_WARNINGS: [&str; 10] = [
    "import.block_kept",
    "import.bruno_secret_empty",
    "import.file_skipped",
    "import.credential_masked",
    "import.har_pseudo_headers",
    "import.har_file_part",
    "import.swagger_form_file",
    "export.duplicate_operation",
    "export.file_content_skipped",
    "export.field_dropped",
];

/// `id → value` of one `.ftl` file, continuation lines joined with `\n`.
fn ftl(lang: &str, file: &str) -> Vec<(String, String)> {
    let path = repo_root().join("locales").join(lang).join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if line.starts_with([' ', '\t', '.', '[', '*', '}']) {
            if let Some((_, v)) = out.last_mut() {
                v.push('\n');
                v.push_str(line.trim());
            }
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            out.push((id.trim().to_string(), value.trim().to_string()));
        }
    }
    out
}

fn message(lang: &str, file: &str, id: &str) -> String {
    ftl(lang, file)
        .into_iter()
        .find(|(k, _)| k == id)
        .map(|(_, v)| v)
        .unwrap_or_else(|| panic!("{lang}/{file} lacks {id}"))
}

#[test]
fn ac17_a_new_codes_registered_with_en_and_vi_messages() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let ids: Vec<String> = ftl(lang, "errors.ftl")
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        let missing: Vec<&str> = NEW_ERRORS
            .iter()
            .chain(NEW_WARNINGS.iter())
            .copied()
            .filter(|c| !ids.contains(&c.replace('.', "-")))
            .collect();
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
}

#[test]
fn ac17_b_field_dropped_selects_on_format() {
    for lang in ["en", "vi"] {
        let value = message(lang, "errors.ftl", "export-field_dropped");
        assert!(value.contains("$format"), "{lang}: {value}");
        assert!(!value.contains("Postman v2.1 has"), "{lang}: {value}");
        assert!(!value.contains("Postman v2.1 không"), "{lang}: {value}");
        for variant in ["postman", "har", "openapi3"] {
            assert!(value.contains(variant), "{lang} lacks {variant}: {value}");
        }
        assert!(!value.contains('—'), "{lang}: {value}");
    }
}

#[test]
fn ac17_d_welcome_hint_lists_the_new_formats() {
    assert_eq!(
        message("en", "workspace.ftl", "workspace-welcome-import-hint"),
        "Postman, Insomnia, OpenAPI, Swagger, Bruno, HAR, cURL"
    );
    let vi = message("vi", "workspace.ftl", "workspace-welcome-import-hint");
    for format in [
        "Postman", "Insomnia", "OpenAPI", "Swagger", "Bruno", "HAR", "cURL",
    ] {
        assert!(vi.contains(format), "vi lacks {format}: {vi}");
    }
}
