//! OpenAPI spec codes: registered, translated in `en` (exact sentence) and `vi`
//! (different text, same arguments) (AC-31.b); `code()`/`args()` of the spec errors.
//! AC-34.b/.c are pinned elsewhere, per the plan line: gate `lock-allowlist`,
//! `layering.rs`, `acceptance_m1/layering.rs` (spec deps, no tokio, `boon`
//! dependents), `m2_model.rs` `ac30_d` (`SPEC_RUST_DEPS`).

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_engine::{ERROR_CODES, WARNING_CODES};
use sendrook_spec::SpecError;
use sendrook_workspace::WorkspaceError;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Contract codes: (code, is an error code, args, `en` sentence).
const CODES: &[(&str, bool, &[&str], &str)] = &[
    (
        "spec.not_found",
        true,
        &["path"],
        "Spec { $path } was not found",
    ),
    (
        "spec.path_invalid",
        true,
        &["path"],
        "{ $path } is not a file inside the specs folder",
    ),
    (
        "spec.exists",
        true,
        &["path"],
        "A spec named { $path } already exists",
    ),
    (
        "spec.changed_on_disk",
        true,
        &["path"],
        "{ $path } changed on disk",
    ),
    (
        "spec.too_large",
        true,
        &["bytes", "max"],
        "The spec is too large ({ $bytes } bytes, limit { $max })",
    ),
    (
        "spec.not_utf8",
        true,
        &["path"],
        "{ $path } is not UTF-8 text",
    ),
    (
        "spec.syntax",
        true,
        &["line", "column"],
        "Syntax error at line { $line }, column { $column }",
    ),
    ("spec.not_openapi", true, &[], "Not an OpenAPI document"),
    (
        "spec.version_unsupported",
        true,
        &["version"],
        "OpenAPI version { $version } is not supported",
    ),
    (
        "spec.sync_expired",
        true,
        &[],
        "The spec changed since the preview. Preview again.",
    ),
    (
        "spec.sync_unknown_item",
        true,
        &["key"],
        "Unknown sync item { $key }",
    ),
    (
        "spec.nothing_selected",
        true,
        &[],
        "Nothing is selected to sync",
    ),
    (
        "spec.schema_required",
        false,
        &["property"],
        "Missing required field { $property }",
    ),
    (
        "spec.schema_unknown_field",
        false,
        &["property"],
        "Unknown field { $property }",
    ),
    (
        "spec.schema_type",
        false,
        &["want", "got"],
        "Expected { $want }, found { $got }",
    ),
    (
        "spec.schema_enum",
        false,
        &["allowed"],
        "Value must be one of { $allowed }",
    ),
    ("spec.schema_empty", false, &[], "Must not be empty"),
    (
        "spec.schema_pattern",
        false,
        &["pattern"],
        "Value does not match { $pattern }",
    ),
    (
        "spec.schema_format",
        false,
        &["format"],
        "Value is not a valid { $format }",
    ),
    (
        "spec.schema_invalid",
        false,
        &["keyword"],
        "Invalid value ({ $keyword })",
    ),
    (
        "spec.operation_no_responses",
        false,
        &["operation"],
        "Operation must define at least one response",
    ),
    (
        "spec.ref_missing",
        false,
        &["ref"],
        "Reference { $ref } does not resolve",
    ),
    (
        "spec.ref_cycle",
        false,
        &["ref"],
        "Reference { $ref } loops back to itself",
    ),
    (
        "spec.ref_external",
        false,
        &["ref"],
        "External reference { $ref } is not followed",
    ),
    (
        "spec.operation_id_duplicate",
        false,
        &["id", "first"],
        "Operation ID { $id } is also used by { $first }",
    ),
    (
        "spec.path_param_undeclared",
        false,
        &["param", "operation"],
        "Path parameter { $param } is not declared in { $operation }",
    ),
    (
        "spec.path_param_unused",
        false,
        &["param", "operation"],
        "Parameter { $param } is not in the path of { $operation }",
    ),
    (
        "spec.path_param_not_required",
        false,
        &["param", "operation"],
        "Path parameter { $param } must be required",
    ),
    (
        "spec.path_param_empty",
        false,
        &["path"],
        "Path { $path } has an empty parameter",
    ),
    (
        "spec.path_ambiguous",
        false,
        &["path", "other"],
        "Path { $path } is ambiguous with { $other }",
    ),
    (
        "spec.operation_no_success",
        false,
        &["operation"],
        "{ $operation } has no success response",
    ),
    (
        "spec.response_no_description",
        false,
        &[],
        "Response is missing a description",
    ),
    (
        "spec.summary_lowercase",
        false,
        &["operation"],
        "Summary should start with a capital letter",
    ),
    (
        "spec.operation_id_missing",
        false,
        &["operation"],
        "{ $operation } has no operation ID",
    ),
    (
        "spec.tag_undefined",
        false,
        &["tag"],
        "Tag { $tag } is not defined",
    ),
    ("spec.no_servers", false, &[], "No servers are defined"),
    (
        "spec.component_unused",
        false,
        &["name"],
        "Component { $name } is never used",
    ),
    (
        "spec.path_trailing_slash",
        false,
        &["path"],
        "Path { $path } ends with a slash",
    ),
    (
        "spec.info_no_description",
        false,
        &[],
        "The API has no description",
    ),
    (
        "spec.sync_duplicate_link",
        false,
        &["operation"],
        "{ $operation } is linked from more than one request; only the first is synced",
    ),
    (
        "spec.sync_undo_stale",
        false,
        &["name"],
        "{ $name } changed after the sync and was not restored",
    ),
];

/// The full text of message `key` in `ftl` (value after `=`, then its indented lines).
fn message(ftl: &str, key: &str) -> Option<String> {
    let mut lines = ftl.lines().skip_while(|l| {
        l.starts_with(' ') || l.split_once('=').is_none_or(|(k, _)| k.trim() != key)
    });
    let (_, first) = lines.next()?.split_once('=')?;
    let rest = lines.take_while(|l| l.starts_with(' ')).map(str::trim);
    Some(
        [first.trim()]
            .into_iter()
            .chain(rest)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn ftl(lang: &str) -> String {
    fs::read_to_string(repo_root().join(format!("locales/{lang}/errors.ftl"))).unwrap()
}

#[test]
fn ac31_b_spec_codes_listed_and_translated_in_en_and_vi() {
    let (en, vi) = (ftl("en"), ftl("vi"));
    for (code, error, args, sentence) in CODES {
        let list = if *error { ERROR_CODES } else { WARNING_CODES };
        assert!(list.contains(code), "{code} not listed");
        let key = code.replace('.', "-");
        let en_text = message(&en, &key).unwrap_or_else(|| panic!("en has no `{key}`"));
        assert_eq!(en_text, *sentence, "en `{key}`");
        let vi_text = message(&vi, &key).unwrap_or_else(|| panic!("vi has no `{key}`"));
        assert_ne!(vi_text, en_text, "vi `{key}` is not translated");
        let used = args.iter().map(|a| format!("${a}"));
        for arg in used.filter(|a| sentence.contains(a.as_str())) {
            assert!(vi_text.contains(&arg), "vi {code} lacks {arg}");
        }
    }
}

/// Argument names, sorted.
fn arg_names(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = args.into_iter().collect();
    names.sort();
    names
}

#[test]
fn spec_error_codes_and_args() {
    let cases = [
        (
            SpecError::Syntax { line: 2, column: 8 },
            "spec.syntax",
            &["column", "line"][..],
        ),
        (SpecError::NotOpenapi, "spec.not_openapi", &[]),
        (
            SpecError::VersionUnsupported {
                version: "3.2.0".into(),
            },
            "spec.version_unsupported",
            &["version"],
        ),
        (
            SpecError::UnknownItem {
                key: "add:GET /x".into(),
            },
            "spec.sync_unknown_item",
            &["key"],
        ),
        (SpecError::NothingSelected, "spec.nothing_selected", &[]),
    ];
    for (err, code, args) in cases {
        assert_eq!(err.code(), code);
        assert_eq!(arg_names(err.args().into_keys()), args, "{code}");
    }
}

#[test]
fn workspace_spec_error_codes_and_args() {
    let path = || "specs/pets.yaml".into();
    let cases = [
        (
            WorkspaceError::SpecNotFound { path: path() },
            "spec.not_found",
            &["path"][..],
        ),
        (
            WorkspaceError::SpecPathInvalid { path: path() },
            "spec.path_invalid",
            &["path"],
        ),
        (
            WorkspaceError::SpecExists { path: path() },
            "spec.exists",
            &["path"],
        ),
        (
            WorkspaceError::SpecChangedOnDisk { path: path() },
            "spec.changed_on_disk",
            &["path"],
        ),
        (
            WorkspaceError::SpecTooLarge { bytes: 9, max: 5 },
            "spec.too_large",
            &["bytes", "max"],
        ),
        (
            WorkspaceError::SpecNotUtf8 { path: path() },
            "spec.not_utf8",
            &["path"],
        ),
    ];
    for (err, code, args) in cases {
        assert_eq!(err.code(), code);
        assert_eq!(arg_names(err.args().into_keys()), args, "{code}");
    }
}
