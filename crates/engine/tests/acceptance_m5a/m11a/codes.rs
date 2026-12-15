//! The new theme and template codes: registered in `ERROR_CODES`/`WARNING_CODES`, error
//! variants with the right `code()` and args, and `errors.ftl` keys (`.` → `-`) with the
//! English sentence of the contract and a Vietnamese text that differs from it.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.e | `ac01_e_*` |

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};
use sendrook_workspace::WorkspaceError;

use super::support::args;

/// › Mã: errors with their args and English sentence.
const ERRORS: &[(&str, &[&str], &str)] = &[
    (
        "color_theme.syntax",
        &["line", "column"],
        "The theme file is not valid JSON (line { $line }, column { $column }).",
    ),
    (
        "color_theme.schema_unsupported",
        &["schema"],
        "This theme file uses an unsupported format: { $schema }.",
    ),
    (
        "color_theme.name_missing",
        &[],
        "The theme file has no name.",
    ),
    (
        "color_theme.no_variant",
        &[],
        "The theme file has neither a light nor a dark version.",
    ),
    (
        "color_theme.too_large",
        &["bytes", "max"],
        "The theme file is too large ({ $bytes } bytes, at most { $max }).",
    ),
    (
        "color_theme.not_found",
        &["id"],
        "Theme { $id } is not installed.",
    ),
    (
        "color_theme.builtin_readonly",
        &["id"],
        "Built-in themes cannot be removed.",
    ),
    (
        "color_theme.no_store",
        &[],
        "Themes cannot be installed: there is no settings folder.",
    ),
    (
        "request_template.not_found",
        &["path"],
        "Template { $path } does not exist.",
    ),
    (
        "request_template.path_invalid",
        &["path"],
        "{ $path } is not a template file in this workspace.",
    ),
    (
        "request_template.exists",
        &["name"],
        "A template named “{ $name }” already exists.",
    ),
    (
        "request_template.name_invalid",
        &["name"],
        "“{ $name }” cannot be used as a template name.",
    ),
    (
        "request_template.snippet_empty",
        &["name"],
        "Snippet “{ $name }” has no headers and no body.",
    ),
    (
        "request_template.not_request",
        &["path"],
        "{ $path } is a snippet, not a request template.",
    ),
    (
        "request_template.no_headers",
        &["path"],
        "Snippet { $path } has no headers to insert.",
    ),
    (
        "request_template.parse",
        &["path"],
        "Template { $path } could not be read.",
    ),
];

/// › Mã: warnings with their args and English sentence.
const WARNINGS: &[(&str, &[&str], &str)] = &[
    (
        "color_theme.unknown_key",
        &["variant", "key"],
        "Unknown colour “{ $key }” in the { $variant } version was ignored.",
    ),
    (
        "color_theme.invalid_color",
        &["variant", "key", "value"],
        "Colour “{ $key }” in the { $variant } version is not valid ({ $value }) and was ignored.",
    ),
    (
        "color_theme.invalid_font",
        &["variant", "key"],
        "Font “{ $key }” in the { $variant } version is not valid and was ignored.",
    ),
    (
        "color_theme.low_contrast",
        &["variant", "pair", "ratio"],
        "Text may be hard to read in the { $variant } version ({ $pair }, contrast { $ratio }:1).",
    ),
    (
        "color_theme.missing",
        &["id"],
        "The chosen theme { $id } is missing or invalid; Sendrook Default is used.",
    ),
    (
        "color_theme.file_skipped",
        &["file"],
        "Theme file { $file } could not be read and was skipped.",
    ),
    (
        "request_template.credential_dropped",
        &["location"],
        "The value of { $location } was left out of the template.",
    ),
    (
        "request_template.parse",
        &["path"],
        "Template { $path } could not be read.",
    ),
];

fn ftl(lang: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `id → value` of every single-line message of a Fluent file.
fn messages(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

#[test]
fn ac01_e_codes_are_registered() {
    for (code, _, _) in ERRORS {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    for (code, _, _) in WARNINGS {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
    }
}

#[test]
fn ac01_e_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one() {
    let en = messages(&ftl("en"));
    let vi = messages(&ftl("vi"));
    for (code, names, sentence) in ERRORS.iter().chain(WARNINGS) {
        let key = code.replace('.', "-");
        let e = en
            .get(&key)
            .unwrap_or_else(|| panic!("en/errors.ftl lacks {key}"));
        assert_eq!(e, sentence, "en {key}");
        let v = vi
            .get(&key)
            .unwrap_or_else(|| panic!("vi/errors.ftl lacks {key}"));
        assert_ne!(v, e, "vi {key} equals en");
        for name in names.iter().filter(|n| e.contains(&format!("${n}"))) {
            assert!(
                v.contains(&format!("${name}")),
                "vi {key} never uses ${name}: {v}"
            );
        }
    }
}

#[test]
fn ac01_e_engine_error_variants_have_code_and_args() {
    let s = String::from;
    type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (
            EngineError::ColorThemeSyntax {
                line: 1,
                column: 10,
            },
            "color_theme.syntax",
            vec![("line", "1"), ("column", "10")],
        ),
        (
            EngineError::ColorThemeSchemaUnsupported {
                schema: s("sendrook.theme/2"),
            },
            "color_theme.schema_unsupported",
            vec![("schema", "sendrook.theme/2")],
        ),
        (
            EngineError::ColorThemeNameMissing,
            "color_theme.name_missing",
            vec![],
        ),
        (
            EngineError::ColorThemeNoVariant,
            "color_theme.no_variant",
            vec![],
        ),
        (
            EngineError::ColorThemeTooLarge {
                bytes: 65_537,
                max: 65_536,
            },
            "color_theme.too_large",
            vec![("bytes", "65537"), ("max", "65536")],
        ),
        (
            EngineError::ColorThemeNotFound { id: s("file:zzz") },
            "color_theme.not_found",
            vec![("id", "file:zzz")],
        ),
        (
            EngineError::ColorThemeBuiltinReadonly {
                id: s("builtin:nord"),
            },
            "color_theme.builtin_readonly",
            vec![("id", "builtin:nord")],
        ),
        (
            EngineError::ColorThemeNoStore,
            "color_theme.no_store",
            vec![],
        ),
        (
            EngineError::TemplateNotRequest {
                path: s("templates/a.snippet.yaml"),
            },
            "request_template.not_request",
            vec![("path", "templates/a.snippet.yaml")],
        ),
        (
            EngineError::TemplateNoHeaders {
                path: s("templates/a.snippet.yaml"),
            },
            "request_template.no_headers",
            vec![("path", "templates/a.snippet.yaml")],
        ),
    ];
    for (e, code, want) in cases {
        assert_eq!(e.code(), code);
        assert_eq!(e.args(), args(&want), "{code}");
    }
}

#[test]
fn ac01_e_workspace_error_variants_have_code_and_args_through_the_engine() {
    let s = String::from;
    let p = "templates/x.req.yaml";
    let cases: Vec<(WorkspaceError, &str, (&str, &str))> = vec![
        (
            WorkspaceError::TemplateNotFound { path: s(p) },
            "request_template.not_found",
            ("path", p),
        ),
        (
            WorkspaceError::TemplatePathInvalid { path: s(p) },
            "request_template.path_invalid",
            ("path", p),
        ),
        (
            WorkspaceError::TemplateExists { name: s("Orders") },
            "request_template.exists",
            ("name", "Orders"),
        ),
        (
            WorkspaceError::TemplateNameInvalid { name: s("a/b") },
            "request_template.name_invalid",
            ("name", "a/b"),
        ),
        (
            WorkspaceError::TemplateSnippetEmpty { name: s("Empty") },
            "request_template.snippet_empty",
            ("name", "Empty"),
        ),
        (
            WorkspaceError::TemplateParse { path: s(p) },
            "request_template.parse",
            ("path", p),
        ),
    ];
    for (e, code, pair) in cases {
        assert_eq!(e.code(), code);
        assert_eq!(e.args(), args(&[pair]), "{code}");
        let wrapped = EngineError::from(e);
        assert_eq!(wrapped.code(), code, "wrapped {code}");
        assert_eq!(wrapped.args(), args(&[pair]), "wrapped {code}");
    }
}
