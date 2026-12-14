// Contract lines these tests rely on, quoted from M9A-CONTEXT.md (Hợp đồng chung, Luật lint):
// "E/W/H = error/warning/hint; cột `path` = `SpecProblem.path`; vị trí (line/column) = khoá ghi
//  ở cột cuối, có thể khác `path`; "pointer vị trí" = JSON pointer của khoá đó"
// | rule | mức | code | args | `path` | ví dụ kích hoạt (trên nền `PETS_V1`) → vị trí |
// | `operation-responses` | E | `spec.operation_no_responses` | `operation` | operation
//   `["paths",<path>,<method>]` | `responses: {}` → khoá `responses` |
// | `operation-operationId-unique` | E | `spec.operation_id_duplicate` | `id`, `first` |
//   `[…,<method>,"operationId"]` | đổi `operationId` của `GET /pets` thành `getPet` → khoá
//   `operationId` của `GET /pets/{id}` (operation thứ hai theo thứ tự) |
// | `path-params` | E | `spec.path_param_undeclared` | `param`, `operation` | operation | bỏ khoá
//   `parameters` của `GET /pets/{id}` → khoá `get` |
// | `path-params` | E | `spec.path_param_unused` | `param`, `operation` | phần tử tham số
//   `[…,"parameters",<i>]` | thêm tham số `{name: x, in: path, required: true, schema: {type:
//   string}}` vào `GET /pets` → phần tử tham số |
// | `path-params` | E | `spec.path_param_not_required` | `param`, `operation` | phần tử tham số |
//   `required: false` cho `id` → phần tử tham số |
// | `path-declarations-must-exist` | E | `spec.path_param_empty` | `path` | `["paths",<path>]` |
//   thêm path item rỗng `/owners/{}: {}` → khoá path |
// | `path-not-ambiguous` | E | `spec.path_ambiguous` | `path`, `other` | `["paths",<path>]` | thêm
//   path item rỗng `/pets/{name}: {}` sau `/pets/{id}` → khoá `/pets/{name}` |
// | `operation-success-response` | W | `spec.operation_no_success` | `operation` | operation |
//   `responses` của `GET /pets/{id}` chỉ có `'404': {description: Not found}` → khoá `responses` |
// | `response-description` | W | `spec.response_no_description` | – | response
//   `[…,"responses",<status>]` ... | `'201': {}` ... → khoá `'201'` |
// | `summary-capital` | W | `spec.summary_lowercase` | `operation` | `[…,<method>,"summary"]` |
//   `summary: list pets` → khoá `summary` |
// | `operation-operationId` | W | `spec.operation_id_missing` | `operation` | operation | bỏ
//   `operationId: createPet` → khoá `post` |
// | `operation-tag-defined` | W | `spec.tag_undefined` | `tag` | `[…,<method>,"tags",<i>]` |
//   `tags: [dogs]` ở `POST /pets` → phần tử `dogs` |
// | `oas3-api-servers` | W | `spec.no_servers` | – | `[]` | bỏ `servers` → khoá `openapi` (dòng 1) |
// | `oas3-unused-component` | W | `spec.component_unused` | `name` | `["components",<kind>,<name>]`
//   | thêm `components.schemas.Unused: {type: object}` → khoá `Unused` |
// | `path-keys-no-trailing-slash` | W | `spec.path_trailing_slash` | `path` | `["paths",<path>]` |
//   đổi path `/pets` thành `/pets/` → khoá path |
// | `info-description` | H | `spec.info_no_description` | – | `["info"]` | bỏ `info.description`
//   → khoá `info` |
// PETS_V1 (fixture, lint clean) lines used below: "15       operationId: listPets",
// "16       summary: List pets", "17-21 parameters: - name: limit / in: query / schema: / type:
// integer", "22-27 responses: '200': description: OK, content: application/json: example: ...",
// "29       tags: [pets]", "30       operationId: createPet", "37-38 '201': description: Created",
// "39   /pets/{id}:", "44-49 parameters: - name: id / in: path / required: true / schema: / type:
// string", "50-52 responses: '200': description: OK" (last lines), "5   description: Pets of the
// **demo** store.", "6-7 servers: - url: https://pets.example.test/v1".

use std::collections::BTreeMap;

use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};

use crate::fixture::PETS_V1;
use crate::map::LineMap;

use super::lint;

/// `PETS_V1` with `from` replaced once by `to`.
fn pets_with(from: &str, to: &str) -> String {
    assert!(PETS_V1.contains(from), "{from}");
    PETS_V1.replacen(from, to, 1)
}

/// `PETS_V1` with `tail` appended (it ends inside `paths`).
fn pets_plus(tail: &str) -> String {
    format!("{PETS_V1}{tail}")
}

/// The expected single problem of an example, shown at the key at `at`.
struct Want<'a> {
    rule: &'a str,
    code: &'a str,
    severity: SpecSeverity,
    path: &'a [&'a str],
    args: &'a [(&'a str, &'a str)],
    at: &'a str,
}

/// Asserts `text` lints to exactly the problem `want` and nothing else.
fn assert_only(text: &str, want: &Want<'_>) -> SpecLint {
    let l = lint(text);
    assert_eq!(l.problems.len(), 1, "{:?}", l.problems);
    let p: &SpecProblem = &l.problems[0];
    assert_eq!(p.rule, want.rule, "{p:?}");
    assert_eq!(p.code, want.code, "{p:?}");
    assert_eq!(p.severity, want.severity, "{p:?}");
    let path: Vec<String> = want.path.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(p.path, path, "{p:?}");
    let args: BTreeMap<String, String> = want
        .args
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    assert_eq!(p.args, args, "{p:?}");
    let at = LineMap::new(text).position(want.at);
    assert_eq!(
        (p.line, p.column, p.end_line, p.end_column),
        (at.line, at.column, at.end_line, at.end_column),
        "{p:?}"
    );
    let n = |s: SpecSeverity| u32::from(want.severity == s);
    assert_eq!(
        (l.errors, l.warnings, l.hints),
        (
            n(SpecSeverity::Error),
            n(SpecSeverity::Warning),
            n(SpecSeverity::Hint)
        )
    );
    l
}

const GET_PETS_RESPONSES: &str = "      responses:\n        '200':\n          description: OK\n          content:\n            application/json:\n              example: [{id: 1, name: Rex}]\n";

const ID_PARAMETERS: &str = "      parameters:\n        - name: id\n          in: path\n          required: true\n          schema:\n            type: string\n";

#[test]
fn pets_v1_is_clean() {
    // "`PETS_V1` (file `specs/pets.yaml`, lint sạch: 0 vấn đề)"
    let l = lint(PETS_V1);
    assert!(l.problems.is_empty(), "{:?}", l.problems);
}

#[test]
fn empty_responses_is_only_operation_responses() {
    // AC-08.a, AC-08.r: no `operation-success-response` on top of `operation-responses`.
    let text = pets_with(GET_PETS_RESPONSES, "      responses: {}\n");
    let l = assert_only(
        &text,
        &Want {
            rule: "operation-responses",
            code: "spec.operation_no_responses",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets", "get"],
            args: &[("operation", "GET /pets")],
            at: "/paths/~1pets/get/responses",
        },
    );
    assert!(
        l.problems
            .iter()
            .all(|p| p.rule != "operation-success-response")
    );
}

#[test]
fn duplicate_operation_id() {
    // AC-08.b
    let text = pets_with("operationId: listPets", "operationId: getPet");
    assert_only(
        &text,
        &Want {
            rule: "operation-operationId-unique",
            code: "spec.operation_id_duplicate",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets/{id}", "get", "operationId"],
            args: &[("id", "getPet"), ("first", "GET /pets")],
            at: "/paths/~1pets~1{id}/get/operationId",
        },
    );
}

#[test]
fn undeclared_path_param() {
    // AC-08.c
    let text = pets_with(ID_PARAMETERS, "");
    assert_only(
        &text,
        &Want {
            rule: "path-params",
            code: "spec.path_param_undeclared",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets/{id}", "get"],
            args: &[("param", "id"), ("operation", "GET /pets/{id}")],
            at: "/paths/~1pets~1{id}/get",
        },
    );
}

#[test]
fn unused_path_param() {
    // AC-08.d: `x` becomes the second parameter of `GET /pets`, after `limit`.
    let text = pets_with(
        "            type: integer\n",
        "            type: integer\n        - name: x\n          in: path\n          required: true\n          schema:\n            type: string\n",
    );
    assert_only(
        &text,
        &Want {
            rule: "path-params",
            code: "spec.path_param_unused",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets", "get", "parameters", "1"],
            args: &[("param", "x"), ("operation", "GET /pets")],
            at: "/paths/~1pets/get/parameters/1",
        },
    );
}

#[test]
fn path_param_not_required() {
    // AC-08.e: the schema leaves `.../parameters/0/required` and `.../parameters/0/in` are dropped.
    let text = pets_with(
        "          in: path\n          required: true",
        "          in: path\n          required: false",
    );
    assert_only(
        &text,
        &Want {
            rule: "path-params",
            code: "spec.path_param_not_required",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets/{id}", "get", "parameters", "0"],
            args: &[("param", "id"), ("operation", "GET /pets/{id}")],
            at: "/paths/~1pets~1{id}/get/parameters/0",
        },
    );
}

#[test]
fn empty_path_param() {
    // AC-08.f
    let text = pets_plus("  /owners/{}: {}\n");
    assert_only(
        &text,
        &Want {
            rule: "path-declarations-must-exist",
            code: "spec.path_param_empty",
            severity: SpecSeverity::Error,
            path: &["paths", "/owners/{}"],
            args: &[("path", "/owners/{}")],
            at: "/paths/~1owners~1{}",
        },
    );
}

#[test]
fn ambiguous_path() {
    // AC-08.g
    let text = pets_plus("  /pets/{name}: {}\n");
    assert_only(
        &text,
        &Want {
            rule: "path-not-ambiguous",
            code: "spec.path_ambiguous",
            severity: SpecSeverity::Error,
            path: &["paths", "/pets/{name}"],
            args: &[("path", "/pets/{name}"), ("other", "/pets/{id}")],
            at: "/paths/~1pets~1{name}",
        },
    );
}

#[test]
fn no_success_response() {
    // AC-08.h: the last lines of PETS_V1 are the responses of `GET /pets/{id}`.
    let tail = "      responses:\n        '200':\n          description: OK\n";
    let head = PETS_V1.strip_suffix(tail).expect("PETS_V1 tail");
    let text =
        format!("{head}      responses:\n        '404':\n          description: Not found\n");
    assert_only(
        &text,
        &Want {
            rule: "operation-success-response",
            code: "spec.operation_no_success",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets/{id}", "get"],
            args: &[("operation", "GET /pets/{id}")],
            at: "/paths/~1pets~1{id}/get/responses",
        },
    );
}

#[test]
fn response_without_description() {
    // AC-08.i
    let text = pets_with(
        "        '201':\n          description: Created\n",
        "        '201': {}\n",
    );
    assert_only(
        &text,
        &Want {
            rule: "response-description",
            code: "spec.response_no_description",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets", "post", "responses", "201"],
            args: &[],
            at: "/paths/~1pets/post/responses/201",
        },
    );
}

#[test]
fn lowercase_summary() {
    // AC-08.j
    let text = pets_with("summary: List pets", "summary: list pets");
    assert_only(
        &text,
        &Want {
            rule: "summary-capital",
            code: "spec.summary_lowercase",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets", "get", "summary"],
            args: &[("operation", "GET /pets")],
            at: "/paths/~1pets/get/summary",
        },
    );
}

#[test]
fn missing_operation_id() {
    // AC-08.k
    let text = pets_with("      operationId: createPet\n", "");
    assert_only(
        &text,
        &Want {
            rule: "operation-operationId",
            code: "spec.operation_id_missing",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets", "post"],
            args: &[("operation", "POST /pets")],
            at: "/paths/~1pets/post",
        },
    );
}

#[test]
fn undefined_tag() {
    // AC-08.l
    let text = pets_with(
        "      tags: [pets]\n      operationId: createPet",
        "      tags: [dogs]\n      operationId: createPet",
    );
    assert_only(
        &text,
        &Want {
            rule: "operation-tag-defined",
            code: "spec.tag_undefined",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets", "post", "tags", "0"],
            args: &[("tag", "dogs")],
            at: "/paths/~1pets/post/tags/0",
        },
    );
}

#[test]
fn no_servers() {
    // AC-08.m
    let text = pets_with("servers:\n  - url: https://pets.example.test/v1\n", "");
    let l = assert_only(
        &text,
        &Want {
            rule: "oas3-api-servers",
            code: "spec.no_servers",
            severity: SpecSeverity::Warning,
            path: &[],
            args: &[],
            at: "/openapi",
        },
    );
    assert_eq!(l.problems[0].line, 1);
}

#[test]
fn unused_component() {
    // AC-08.n
    let text = pets_plus("components:\n  schemas:\n    Unused:\n      type: object\n");
    assert_only(
        &text,
        &Want {
            rule: "oas3-unused-component",
            code: "spec.component_unused",
            severity: SpecSeverity::Warning,
            path: &["components", "schemas", "Unused"],
            args: &[("name", "Unused")],
            at: "/components/schemas/Unused",
        },
    );
}

#[test]
fn trailing_slash_path() {
    // AC-08.o
    let text = pets_with("  /pets:\n", "  /pets/:\n");
    assert_only(
        &text,
        &Want {
            rule: "path-keys-no-trailing-slash",
            code: "spec.path_trailing_slash",
            severity: SpecSeverity::Warning,
            path: &["paths", "/pets/"],
            args: &[("path", "/pets/")],
            at: "/paths/~1pets~1",
        },
    );
}

#[test]
fn missing_info_description_is_a_hint() {
    // AC-08.p, AC-08.s: `errors`/`warnings` 0, `hints` 1 (checked by `assert_only`).
    let text = pets_with("  description: Pets of the **demo** store.\n", "");
    assert_only(
        &text,
        &Want {
            rule: "info-description",
            code: "spec.info_no_description",
            severity: SpecSeverity::Hint,
            path: &["info"],
            args: &[],
            at: "/info",
        },
    );
}

#[test]
fn recursive_schema_is_not_a_cycle() {
    // AC-08.q: "spec đệ quy hợp lệ (`Node.properties.next.$ref: '#/components/schemas/Node'`)
    // → 0 `ref-cycle`"
    let text = pets_plus(
        "components:\n  schemas:\n    Node:\n      type: object\n      properties:\n        next:\n          $ref: '#/components/schemas/Node'\n",
    );
    let l = lint(&text);
    assert!(
        l.problems.iter().all(|p| p.rule != "ref-cycle"),
        "{:?}",
        l.problems
    );
}
