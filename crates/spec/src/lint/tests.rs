// Contract lines these tests rely on, quoted from M9A-CONTEXT.md (Hợp đồng chung):
// "`pub fn lint(text: &str) -> SpecLint`"
// "`SpecProblem { rule: String, code: String, severity: SpecSeverity, path: Vec<String>,
//  line: u32, column: u32, end_line: u32, end_column: u32, args: BTreeMap<String, String>,
//  message: String }` — `path` = đoạn pointer đã unescape (cột `path` của bảng Luật lint);
//  vị trí 1-based ... `message` = câu `en` của › Mã với args đã thay giá trị"
// "`SpecLint { version, paths, operations, errors, warnings, hints, problems }` — `problems`
//  sắp theo (`line`, `column`, `rule`); `version` = giá trị chuỗi của `openapi` / `swagger`
//  khi có (kể cả bản không hỗ trợ: `"3.2.0"`, `"2.0"`) ... bản không hỗ trợ → `paths 0`,
//  `operations 0`, chỉ một vấn đề `spec.version_unsupported` (D28)"
// "`pub mod map { pub struct LineMap; impl LineMap { pub fn new(text: &str) -> LineMap;
//  pub fn position(&self, pointer: &str) -> Position } }`"
// Luật lint table: "(parse) | E | `spec.syntax` | `line`, `column` | `[]`";
// "(version) | E | `spec.not_openapi` / `spec.version_unsupported` | – / `version` | `[]` /
//  `["openapi"]` hoặc `["swagger"]` | AC-06.g → `1:1` / AC-07.f → khoá `openapi`/`swagger`";
// "`ref-unresolved` / `ref-cycle` / `ref-external` | E / E / W | `spec.ref_missing` /
//  `spec.ref_cycle` / `spec.ref_external` | `ref` | object chứa `$ref` | AC-09 → khoá `$ref`".
// › Mã (en): `spec.summary_lowercase` "Summary should start with a capital letter";
// `spec.operation_no_responses` "Operation must define at least one response";
// `spec.response_no_description` "Response is missing a description";
// `spec.not_openapi` "Not an OpenAPI document";
// `spec.version_unsupported {version}` "OpenAPI version { $version } is not supported";
// `spec.ref_missing {ref}` "Reference { $ref } does not resolve".
// Engine skeleton text of `spec_create`: "`openapi: 3.1.0` / `info:` / `  title: <name>` /
// `  version: 1.0.0` / `servers:` / `  - url: http://localhost:8080` / `paths: {}`".

use std::collections::BTreeMap;

use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};

use crate::fixture::{PETS_V1, PETS_V2, PETS_V3, USERS_SPEC};
use crate::map::LineMap;

use super::lint;

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn path(segments: &[&str]) -> Vec<String> {
    segments.iter().map(|s| (*s).to_owned()).collect()
}

/// `PETS_V1` with `from` replaced once by `to`.
fn pets_with(from: &str, to: &str) -> String {
    assert!(PETS_V1.contains(from), "{from}");
    PETS_V1.replacen(from, to, 1)
}

/// Problems of `rule`.
fn of_rule<'a>(lint: &'a SpecLint, rule: &str) -> Vec<&'a SpecProblem> {
    lint.problems.iter().filter(|p| p.rule == rule).collect()
}

/// Asserts `p` sits at the key at `pointer` of `text`.
fn assert_at(text: &str, p: &SpecProblem, pointer: &str) {
    let at = LineMap::new(text).position(pointer);
    assert_eq!(
        (p.line, p.column, p.end_line, p.end_column),
        (at.line, at.column, at.end_line, at.end_column),
        "{p:?}"
    );
}

/// 1-based line of the first line of `text` containing `needle`.
fn line_of(text: &str, needle: &str) -> u32 {
    let i = text.lines().position(|l| l.contains(needle)).expect(needle);
    u32::try_from(i + 1).unwrap()
}

#[test]
fn users_spec_counts_and_order() {
    // AC-06.a
    let l = lint(USERS_SPEC);
    assert_eq!(l.version.as_deref(), Some("3.1.0"));
    assert_eq!(
        (l.paths, l.operations, l.errors, l.warnings, l.hints),
        (2, 2, 1, 2, 0)
    );
    let lines: Vec<u32> = l.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [12, 25, 28], "{:?}", l.problems);
}

#[test]
fn users_spec_problems_exactly() {
    // AC-06.b, AC-06.c, AC-06.d, AC-06.e
    let l = lint(USERS_SPEC);
    assert_eq!(l.problems.len(), 3, "{:?}", l.problems);
    let want = [
        SpecProblem {
            rule: "summary-capital".into(),
            code: "spec.summary_lowercase".into(),
            severity: SpecSeverity::Warning,
            path: path(&["paths", "/users", "get", "summary"]),
            line: 12,
            column: 7,
            end_line: 12,
            end_column: 14,
            args: args(&[("operation", "GET /users")]),
            message: "Summary should start with a capital letter".into(),
        },
        SpecProblem {
            rule: "operation-responses".into(),
            code: "spec.operation_no_responses".into(),
            severity: SpecSeverity::Error,
            path: path(&["paths", "/users/{id}", "delete"]),
            line: 25,
            column: 7,
            end_line: 25,
            end_column: 16,
            args: args(&[("operation", "DELETE /users/{id}")]),
            message: "Operation must define at least one response".into(),
        },
        SpecProblem {
            rule: "response-description".into(),
            code: "spec.response_no_description".into(),
            severity: SpecSeverity::Warning,
            path: path(&["components", "responses", "UserList"]),
            line: 28,
            column: 5,
            end_line: 28,
            end_column: 13,
            args: BTreeMap::new(),
            message: "Response is missing a description".into(),
        },
    ];
    assert_eq!(l.problems, want);
}

#[test]
fn users_spec_has_no_schema_problem() {
    // AC-07.e: rule problems win over schema leaves at and below their position pointer.
    let l = lint(USERS_SPEC);
    assert!(of_rule(&l, "oas3-schema").is_empty(), "{:?}", l.problems);
}

#[test]
fn clean_specs_have_no_error_or_warning() {
    // AC-06.f
    let skeleton = "openapi: 3.1.0\ninfo:\n  title: Orders\n  version: 1.0.0\nservers:\n  - url: http://localhost:8080\npaths: {}\n";
    for text in [PETS_V1, PETS_V2, PETS_V3, skeleton] {
        let l = lint(text);
        assert_eq!((l.errors, l.warnings), (0, 0), "{:?}", l.problems);
        assert!(
            l.problems.iter().all(|p| p.severity == SpecSeverity::Hint),
            "{:?}",
            l.problems
        );
    }
}

#[test]
fn empty_text_is_not_openapi() {
    // AC-06.g
    let l = lint("");
    assert_eq!(l.version, None);
    assert_eq!((l.errors, l.warnings, l.hints), (1, 0, 0));
    assert_eq!(
        l.problems,
        [SpecProblem {
            rule: l.problems[0].rule.clone(),
            code: "spec.not_openapi".into(),
            severity: SpecSeverity::Error,
            path: vec![],
            line: 1,
            column: 1,
            end_line: l.problems[0].end_line,
            end_column: l.problems[0].end_column,
            args: BTreeMap::new(),
            message: "Not an OpenAPI document".into(),
        }]
    );
}

#[test]
fn unsupported_versions_are_one_error_at_their_key() {
    // AC-07.f: "`openapi: 3.2.0` → ... `swagger: "2.0"` → `{version: "2.0"}`"
    let v32 = PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1);
    let swagger2 = PETS_V1.replacen("openapi: 3.0.3", "swagger: \"2.0\"", 1);
    for (text, key, version) in [
        (v32.as_str(), "openapi", "3.2.0"),
        (swagger2.as_str(), "swagger", "2.0"),
    ] {
        let l = lint(text);
        assert_eq!(l.version.as_deref(), Some(version));
        assert_eq!((l.paths, l.operations), (0, 0));
        assert_eq!((l.errors, l.warnings, l.hints), (1, 0, 0));
        assert_eq!(l.problems.len(), 1, "{:?}", l.problems);
        let p = &l.problems[0];
        assert_eq!(p.code, "spec.version_unsupported");
        assert_eq!(p.severity, SpecSeverity::Error);
        assert_eq!(p.path, path(&[key]));
        assert_eq!(p.args, args(&[("version", version)]));
        assert_eq!(
            p.message,
            format!("OpenAPI version {version} is not supported")
        );
        assert_at(text, p, &format!("/{key}"));
    }
}

#[test]
fn missing_ref_is_reported_at_its_key() {
    // AC-09.a
    let text = pets_with(
        "          schema:\n            type: integer",
        "          schema:\n            $ref: '#/components/schemas/Nope'",
    );
    let l = lint(&text);
    assert_eq!(l.problems.len(), 1, "{:?}", l.problems);
    let p = &l.problems[0];
    assert_eq!(p.rule, "ref-unresolved");
    assert_eq!(p.code, "spec.ref_missing");
    assert_eq!(p.severity, SpecSeverity::Error);
    assert_eq!(
        p.path,
        path(&["paths", "/pets", "get", "parameters", "0", "schema"])
    );
    assert_eq!(p.args, args(&[("ref", "#/components/schemas/Nope")]));
    assert_eq!(
        p.message,
        "Reference #/components/schemas/Nope does not resolve"
    );
    assert_eq!(p.line, line_of(&text, "$ref: '#/components/schemas/Nope'"));
    assert_at(&text, p, "/paths/~1pets/get/parameters/0/schema/$ref");
}

#[test]
fn ref_cycle_is_one_problem_per_ref_node() {
    // AC-09.b, AC-09.d (the cycle sits in components nobody uses)
    let text = format!(
        "{PETS_V1}components:\n  schemas:\n    A:\n      $ref: '#/components/schemas/B'\n    B:\n      $ref: '#/components/schemas/A'\n"
    );
    let l = lint(&text);
    let cycle = of_rule(&l, "ref-cycle");
    assert_eq!(cycle.len(), 2, "{:?}", l.problems);
    for (p, name, target) in [(cycle[0], "A", "B"), (cycle[1], "B", "A")] {
        let reference = format!("#/components/schemas/{target}");
        assert_eq!(p.code, "spec.ref_cycle");
        assert_eq!(p.severity, SpecSeverity::Error);
        assert_eq!(p.path, path(&["components", "schemas", name]));
        assert_eq!(p.args, args(&[("ref", reference.as_str())]));
        assert_eq!(p.line, line_of(&text, &format!("$ref: '{reference}'")));
        assert_at(&text, p, &format!("/components/schemas/{name}/$ref"));
    }
}

#[test]
fn missing_ref_in_unused_component_is_reported() {
    // AC-09.d
    let text = format!(
        "{PETS_V1}components:\n  schemas:\n    Unused:\n      $ref: '#/components/schemas/Nope'\n"
    );
    let l = lint(&text);
    let missing = of_rule(&l, "ref-unresolved");
    assert_eq!(missing.len(), 1, "{:?}", l.problems);
    assert_eq!(missing[0].path, path(&["components", "schemas", "Unused"]));
    assert_at(&text, missing[0], "/components/schemas/Unused/$ref");
}

#[test]
fn external_ref_is_a_warning_and_not_read() {
    // AC-09.c
    let text = pets_with(
        "          schema:\n            type: integer",
        "          schema:\n            $ref: './common.yaml#/X'",
    );
    let l = lint(&text);
    let external = of_rule(&l, "ref-external");
    assert_eq!(external.len(), 1, "{:?}", l.problems);
    let p = external[0];
    assert_eq!(p.code, "spec.ref_external");
    assert_eq!(p.severity, SpecSeverity::Warning);
    assert_eq!(p.args, args(&[("ref", "./common.yaml#/X")]));
    assert_at(&text, p, "/paths/~1pets/get/parameters/0/schema/$ref");
    assert!(of_rule(&l, "ref-unresolved").is_empty(), "{:?}", l.problems);
}

#[test]
fn percent_encoded_ref_to_existing_path_is_clean() {
    // AC-09.e
    let text = format!("{PETS_V1}  /animals/{{id}}:\n    $ref: '#/paths/~1pets~1%7Bid%7D'\n");
    let l = lint(&text);
    assert!(
        l.problems.iter().all(|p| !p.rule.starts_with("ref-")),
        "{:?}",
        l.problems
    );
}

#[test]
fn broken_syntax_is_one_error_at_the_parser_position() {
    // AC-11.f
    let l = lint("openapi: 3.0.3\npaths: [\n");
    assert_eq!(l.version, None);
    assert_eq!(l.problems.len(), 1, "{:?}", l.problems);
    let p = &l.problems[0];
    assert_eq!(p.code, "spec.syntax");
    assert_eq!(p.severity, SpecSeverity::Error);
    assert_eq!(p.path, Vec::<String>::new());
    assert_eq!(p.line, 2);
    assert_eq!(p.args["line"], "2");
    assert_eq!(p.args["column"], p.column.to_string());
    assert_eq!(
        p.message,
        format!("Syntax error at line 2, column {}", p.column)
    );
}

#[test]
fn tab_indent_is_syntax_and_comment_only_is_not_openapi() {
    // AC-11.g
    let tab = lint("openapi: 3.0.3\ninfo:\n\ttitle: x\n");
    let codes: Vec<&str> = tab.problems.iter().map(|p| p.code.as_str()).collect();
    assert_eq!(codes, ["spec.syntax"]);
    let comment = lint("# only a comment\n");
    let codes: Vec<&str> = comment.problems.iter().map(|p| p.code.as_str()).collect();
    assert_eq!(codes, ["spec.not_openapi"]);
    assert_eq!(comment.version, None);
}
