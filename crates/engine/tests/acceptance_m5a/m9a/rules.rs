//! AC-08.a–s: each rule of the lint table fires exactly its own problem on `PETS_V1`
//! changed only where the table's example says (line numbers are those of `PETS_V1`).

use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};

use super::support::*;

/// `PETS_V1` with `from` replaced by `to` (which must occur exactly once).
fn edit(from: &str, to: &str) -> String {
    assert_eq!(PETS_V1.matches(from).count(), 1, "{from:?}");
    PETS_V1.replacen(from, to, 1)
}

/// The only problem of `text`.
fn only(text: &str) -> (SpecLint, SpecProblem) {
    let lint = sendrook_spec::lint(text);
    assert_eq!(lint.problems.len(), 1, "{lint:#?}\n{text}");
    let p = lint.problems[0].clone();
    (lint, p)
}

#[track_caller]
fn check(
    p: &SpecProblem,
    rule: &str,
    code: &str,
    severity: SpecSeverity,
    path: &[&str],
    a: &[(&str, &str)],
) {
    assert_eq!(
        (p.rule.as_str(), p.code.as_str(), p.severity),
        (rule, code, severity),
        "{p:?}"
    );
    assert_eq!(
        p.path,
        path.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(p.args, args(a));
}

const GET_PETS_RESPONSES: &str = "      responses:\n        '200':\n          description: OK\n          content:\n            application/json:\n              example: [{id: 1, name: Rex}]\n";
const GET_PET_PARAMETERS: &str = "      parameters:\n        - name: id\n          in: path\n          required: true\n          schema:\n            type: string\n";

#[test]
fn ac08_a_empty_responses_is_operation_responses() {
    let (lint, p) = only(&edit(GET_PETS_RESPONSES, "      responses: {}\n"));
    check(
        &p,
        "operation-responses",
        "spec.operation_no_responses",
        SpecSeverity::Error,
        &["paths", "/pets", "get"],
        &[("operation", "GET /pets")],
    );
    assert_eq!((p.line, p.column), (22, 7));
    assert!(
        lint.problems
            .iter()
            .all(|p| p.rule != "operation-success-response")
    );
}

#[test]
fn ac08_b_duplicate_operation_id_on_the_second_operation() {
    let (_, p) = only(&edit("operationId: listPets", "operationId: getPet"));
    check(
        &p,
        "operation-operationId-unique",
        "spec.operation_id_duplicate",
        SpecSeverity::Error,
        &["paths", "/pets/{id}", "get", "operationId"],
        &[("id", "getPet"), ("first", "GET /pets")],
    );
    assert_eq!((p.line, p.column), (42, 7));
}

#[test]
fn ac08_c_undeclared_path_parameter_at_the_method_key() {
    let (_, p) = only(&edit(GET_PET_PARAMETERS, ""));
    check(
        &p,
        "path-params",
        "spec.path_param_undeclared",
        SpecSeverity::Error,
        &["paths", "/pets/{id}", "get"],
        &[("param", "id"), ("operation", "GET /pets/{id}")],
    );
    assert_eq!((p.line, p.column), (40, 5));
}

#[test]
fn ac08_d_unused_path_parameter_at_its_element() {
    let text = edit(
        "      parameters:\n        - name: limit\n",
        "      parameters:\n        - name: x\n          in: path\n          required: true\n          schema:\n            type: string\n        - name: limit\n",
    );
    let (_, p) = only(&text);
    check(
        &p,
        "path-params",
        "spec.path_param_unused",
        SpecSeverity::Error,
        &["paths", "/pets", "get", "parameters", "0"],
        &[("param", "x"), ("operation", "GET /pets")],
    );
    assert_eq!(p.line, 18);
}

#[test]
fn ac08_e_path_parameter_not_required_at_its_element() {
    let (_, p) = only(&edit(
        "          required: true\n",
        "          required: false\n",
    ));
    check(
        &p,
        "path-params",
        "spec.path_param_not_required",
        SpecSeverity::Error,
        &["paths", "/pets/{id}", "get", "parameters", "0"],
        &[("param", "id"), ("operation", "GET /pets/{id}")],
    );
    assert_eq!(p.line, 45);
}

#[test]
fn ac08_f_empty_path_parameter_at_the_path_key() {
    let (_, p) = only(&format!("{PETS_V1}  /owners/{{}}: {{}}\n"));
    check(
        &p,
        "path-declarations-must-exist",
        "spec.path_param_empty",
        SpecSeverity::Error,
        &["paths", "/owners/{}"],
        &[("path", "/owners/{}")],
    );
    assert_eq!((p.line, p.column), (53, 3));
}

#[test]
fn ac08_g_ambiguous_path_at_the_later_path_key() {
    let (_, p) = only(&format!("{PETS_V1}  /pets/{{name}}: {{}}\n"));
    check(
        &p,
        "path-not-ambiguous",
        "spec.path_ambiguous",
        SpecSeverity::Error,
        &["paths", "/pets/{name}"],
        &[("path", "/pets/{name}"), ("other", "/pets/{id}")],
    );
    assert_eq!((p.line, p.column), (53, 3));
}

#[test]
fn ac08_h_no_success_response_at_the_responses_key() {
    let tail = "        '200':\n          description: OK\n";
    assert!(PETS_V1.ends_with(tail));
    let text = format!(
        "{}        '404':\n          description: Not found\n",
        &PETS_V1[..PETS_V1.len() - tail.len()]
    );
    let (_, p) = only(&text);
    check(
        &p,
        "operation-success-response",
        "spec.operation_no_success",
        SpecSeverity::Warning,
        &["paths", "/pets/{id}", "get"],
        &[("operation", "GET /pets/{id}")],
    );
    assert_eq!((p.line, p.column), (50, 7));
}

#[test]
fn ac08_i_response_without_description_at_the_status_key() {
    let (_, p) = only(&edit(
        "        '201':\n          description: Created\n",
        "        '201': {}\n",
    ));
    check(
        &p,
        "response-description",
        "spec.response_no_description",
        SpecSeverity::Warning,
        &["paths", "/pets", "post", "responses", "201"],
        &[],
    );
    assert_eq!((p.line, p.column), (37, 9));
}

#[test]
fn ac08_j_lowercase_summary_at_the_summary_key() {
    let (_, p) = only(&edit("summary: List pets", "summary: list pets"));
    check(
        &p,
        "summary-capital",
        "spec.summary_lowercase",
        SpecSeverity::Warning,
        &["paths", "/pets", "get", "summary"],
        &[("operation", "GET /pets")],
    );
    assert_eq!((p.line, p.column), (16, 7));
}

#[test]
fn ac08_k_missing_operation_id_at_the_method_key() {
    let (_, p) = only(&edit("      operationId: createPet\n", ""));
    check(
        &p,
        "operation-operationId",
        "spec.operation_id_missing",
        SpecSeverity::Warning,
        &["paths", "/pets", "post"],
        &[("operation", "POST /pets")],
    );
    assert_eq!((p.line, p.column), (28, 5));
}

#[test]
fn ac08_l_undefined_tag_at_its_element() {
    let (_, p) = only(&edit(
        "      tags: [pets]\n      operationId: createPet",
        "      tags: [dogs]\n      operationId: createPet",
    ));
    check(
        &p,
        "operation-tag-defined",
        "spec.tag_undefined",
        SpecSeverity::Warning,
        &["paths", "/pets", "post", "tags", "0"],
        &[("tag", "dogs")],
    );
    assert_eq!(p.line, 29);
}

#[test]
fn ac08_m_no_servers_at_line_1() {
    let (_, p) = only(&edit(
        "servers:\n  - url: https://pets.example.test/v1\n",
        "",
    ));
    check(
        &p,
        "oas3-api-servers",
        "spec.no_servers",
        SpecSeverity::Warning,
        &[],
        &[],
    );
    assert_eq!((p.line, p.column), (1, 1));
}

#[test]
fn ac08_n_unused_component_at_its_key() {
    let text = format!("{PETS_V1}components:\n  schemas:\n    Unused:\n      type: object\n");
    let (_, p) = only(&text);
    check(
        &p,
        "oas3-unused-component",
        "spec.component_unused",
        SpecSeverity::Warning,
        &["components", "schemas", "Unused"],
        &[("name", "Unused")],
    );
    assert_eq!((p.line, p.column), (55, 5));
}

#[test]
fn ac08_o_trailing_slash_at_the_path_key() {
    let (_, p) = only(&edit("  /pets:\n", "  /pets/:\n"));
    check(
        &p,
        "path-keys-no-trailing-slash",
        "spec.path_trailing_slash",
        SpecSeverity::Warning,
        &["paths", "/pets/"],
        &[("path", "/pets/")],
    );
    assert_eq!((p.line, p.column), (12, 3));
}

#[test]
fn ac08_p_missing_info_description_is_a_hint_at_info() {
    let (_, p) = only(&edit("  description: Pets of the **demo** store.\n", ""));
    check(
        &p,
        "info-description",
        "spec.info_no_description",
        SpecSeverity::Hint,
        &["info"],
        &[],
    );
    assert_eq!((p.line, p.column), (2, 1));
}

#[test]
fn ac08_q_valid_recursive_schema_is_no_cycle() {
    let text = format!(
        "{}components:\n  schemas:\n    Node:\n      type: object\n      properties:\n        next:\n          $ref: '#/components/schemas/Node'\n",
        PETS_V1.replacen(
            "            type: integer\n",
            "            $ref: '#/components/schemas/Node'\n",
            1
        )
    );
    let lint = sendrook_spec::lint(&text);
    assert!(
        lint.problems.iter().all(|p| p.rule != "ref-cycle"),
        "{lint:#?}"
    );
}

#[test]
fn ac08_r_operation_responses_suppresses_success_response() {
    let lint = sendrook_spec::lint(&edit(GET_PETS_RESPONSES, "      responses: {}\n"));
    let rules: Vec<&str> = lint.problems.iter().map(|p| p.rule.as_str()).collect();
    assert_eq!(rules, ["operation-responses"]);
}

#[test]
fn ac08_s_hints_count_only_as_hints() {
    let (lint, _) = only(&edit("  description: Pets of the **demo** store.\n", ""));
    assert_eq!((lint.errors, lint.warnings, lint.hints), (0, 0, 1));
}
