//! AC-15.b: every D10 code is in `ERROR_CODES` / `WARNING_CODES` and has an en + vi key
//! (`.` → `-`) in `locales/<lang>/errors.ftl`.

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

use crate::m4::common::repo_root;

const D10_ERRORS: [&str; 16] = [
    "import.curl_not_curl",
    "import.curl_syntax",
    "import.curl_missing_url",
    "import.unknown_format",
    "import.empty",
    "import.json",
    "import.yaml",
    "import.unsupported_version",
    "import.invalid",
    "import.too_large",
    "import.unreadable",
    "import.preview_expired",
    "export.not_a_request",
    "export.not_a_container",
    "export.not_an_item",
    "export.write",
];

const D10_WARNINGS: [&str; 19] = [
    "import.auth_unsupported",
    "import.script_kept",
    "import.graphql_as_raw",
    "import.file_outside_workspace",
    "import.body_disabled",
    "import.resource_skipped",
    "import.template_tag",
    "import.var_flattened",
    "import.ref_cycle",
    "import.external_ref",
    "import.server_ignored",
    "import.env_renamed",
    "import.global_exists",
    "import.curl_unsupported_option",
    "export.credential_masked",
    "export.header_unsupported",
    "export.setting_unsupported",
    "export.auth_unsupported",
    "export.example_body_skipped",
];

/// Message ids defined in an `.ftl` text (`id = …` at the start of a line).
fn ftl_ids(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| l.split_once('=').map(|(id, _)| id.trim()))
        .collect()
}

#[test]
fn ac15_b_d10_codes_registered_with_en_and_vi_messages() {
    for code in D10_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for code in D10_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let path = repo_root().join("locales").join(lang).join("errors.ftl");
        let text = std::fs::read_to_string(&path).unwrap();
        let ids = ftl_ids(&text);
        let missing: Vec<&str> = D10_ERRORS
            .iter()
            .chain(D10_WARNINGS.iter())
            .copied()
            .filter(|c| !ids.contains(&c.replace('.', "-").as_str()))
            .collect();
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
}
