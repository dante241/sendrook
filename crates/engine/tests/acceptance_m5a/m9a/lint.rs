//! AC-06.a–h, AC-07.a–f, AC-12.b: `sendrook_spec::lint` of the demo spec, the official
//! schema checks, unsupported versions, and `Engine::spec_lint` off the runtime.

use std::time::Duration;

use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};

use super::support::*;

fn problem(lint: &SpecLint, line: u32) -> &SpecProblem {
    lint.problems
        .iter()
        .find(|p| p.line == line)
        .unwrap_or_else(|| panic!("no problem at line {line}: {lint:?}"))
}

fn schema_problems(lint: &SpecLint) -> Vec<&SpecProblem> {
    lint.problems
        .iter()
        .filter(|p| p.rule == "oas3-schema")
        .collect()
}

fn path(p: &SpecProblem) -> Vec<&str> {
    p.path.iter().map(String::as_str).collect()
}

fn span(p: &SpecProblem) -> (u32, u32, u32, u32) {
    (p.line, p.column, p.end_line, p.end_column)
}

#[test]
fn ac06_a_users_spec_counts_and_three_problems_by_line() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    assert_eq!(lint.version.as_deref(), Some("3.1.0"));
    assert_eq!((lint.paths, lint.operations), (2, 2));
    assert_eq!((lint.errors, lint.warnings, lint.hints), (1, 2, 0));
    let lines: Vec<u32> = lint.problems.iter().map(|p| p.line).collect();
    assert_eq!(lines, [12, 25, 28], "{lint:?}");
}

#[test]
fn ac06_b_line_12_lowercase_summary() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    let p = problem(&lint, 12);
    assert_eq!(
        (p.rule.as_str(), p.code.as_str(), p.severity),
        (
            "summary-capital",
            "spec.summary_lowercase",
            SpecSeverity::Warning
        )
    );
    assert_eq!(path(p), ["paths", "/users", "get", "summary"]);
    assert_eq!(span(p), (12, 7, 12, 14));
    assert_eq!(p.args, args(&[("operation", "GET /users")]));
}

#[test]
fn ac06_c_users_spec_delete_has_no_responses() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    let p = problem(&lint, 25);
    assert_eq!(
        (p.rule.as_str(), p.code.as_str(), p.severity),
        (
            "operation-responses",
            "spec.operation_no_responses",
            SpecSeverity::Error
        )
    );
    assert_eq!(path(p), ["paths", "/users/{id}", "delete"]);
    assert_eq!(span(p), (25, 7, 25, 16));
    assert_eq!(p.args, args(&[("operation", "DELETE /users/{id}")]));
}

#[test]
fn ac06_d_line_28_response_without_description() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    let p = problem(&lint, 28);
    assert_eq!(
        (p.rule.as_str(), p.code.as_str(), p.severity),
        (
            "response-description",
            "spec.response_no_description",
            SpecSeverity::Warning
        )
    );
    assert_eq!(path(p), ["components", "responses", "UserList"]);
    assert_eq!(span(p), (28, 5, 28, 13));
}

#[test]
fn ac06_e_messages_are_the_english_sentences() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    let messages: Vec<&str> = lint.problems.iter().map(|p| p.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Summary should start with a capital letter",
            "Operation must define at least one response",
            "Response is missing a description",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_pets_specs_and_the_starter_text_have_no_errors_or_warnings() {
    let fx = fx(&[]).await;
    let starter = fx.engine.spec_create("Users API").await.unwrap().text;
    for text in [PETS_V1, PETS_V2, PETS_V3, starter.as_str()] {
        let lint = sendrook_spec::lint(text);
        let bad: Vec<_> = lint
            .problems
            .iter()
            .filter(|p| p.severity != SpecSeverity::Hint)
            .collect();
        assert!(bad.is_empty(), "{bad:?}\n{text}");
        assert_eq!((lint.errors, lint.warnings), (0, 0));
    }
}

#[test]
fn ac06_g_empty_text_is_not_openapi() {
    let lint = sendrook_spec::lint("");
    assert_eq!(lint.version, None);
    assert_eq!(lint.problems.len(), 1, "{lint:?}");
    let p = &lint.problems[0];
    assert_eq!(
        (p.code.as_str(), p.severity, p.line, p.column),
        ("spec.not_openapi", SpecSeverity::Error, 1, 1)
    );
    assert!(p.path.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_h_engine_lint_equals_the_crate_lint() {
    let fx = fx(&[]).await;
    let got = fx.engine.spec_lint(USERS_SPEC.into()).await.unwrap();
    assert_eq!(got, sendrook_spec::lint(USERS_SPEC));
}

#[test]
fn ac07_a_external_schema_urls_are_never_fetched() {
    let text = USERS_SPEC.replacen(
        "openapi: 3.1.0\n",
        "openapi: 3.1.0\n$schema: https://example.test/s.json\n$id: https://example.test/id.json\njsonSchemaDialect: https://example.test/dialect\n",
        1,
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(sendrook_spec::lint(&text)).unwrap());
    let lint = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("lint did not finish");
    assert_eq!(lint.version.as_deref(), Some("3.1.0"));
}

#[test]
fn ac07_b_parameter_without_in_is_one_schema_required() {
    let text = PETS_V1.replacen("          in: query\n", "", 1);
    let lint = sendrook_spec::lint(&text);
    let schema = schema_problems(&lint);
    assert_eq!(schema.len(), 1, "{lint:?}");
    let p = schema[0];
    assert_eq!(
        (p.code.as_str(), p.severity, p.line),
        ("spec.schema_required", SpecSeverity::Error, 18)
    );
    assert_eq!(p.args, args(&[("property", "in")]));
}

#[test]
fn ac07_c_integer_info_version_is_one_schema_type() {
    let text = PETS_V1.replacen("  version: 1.0.0\n", "  version: 1\n", 1);
    let lint = sendrook_spec::lint(&text);
    let schema = schema_problems(&lint);
    assert_eq!(schema.len(), 1, "{lint:?}");
    assert_eq!(
        (schema[0].code.as_str(), schema[0].line),
        ("spec.schema_type", 4)
    );
    assert_eq!(
        schema[0].args,
        args(&[("want", "string"), ("got", "integer")])
    );
}

#[test]
fn ac07_d_3_1_unknown_schema_type_is_one_schema_problem() {
    let text = format!(
        "{}components:\n  schemas:\n    Pet:\n      type: objekt\n",
        // `limit` uses `Pet`, so no unused-component problem sits above the schema leaf.
        PETS_V1
            .replacen("openapi: 3.0.3", "openapi: 3.1.0", 1)
            .replacen(
                "            type: integer\n",
                "            $ref: '#/components/schemas/Pet'\n",
                1
            )
    );
    let lint = sendrook_spec::lint(&text);
    let schema = schema_problems(&lint);
    assert_eq!(schema.len(), 1, "{lint:?}");
    assert_eq!(schema[0].severity, SpecSeverity::Error);
    assert!(
        schema[0].code.starts_with("spec.schema_"),
        "{:?}",
        schema[0]
    );
    assert_eq!(schema[0].line, 56);
}

#[test]
fn ac07_e_users_spec_has_no_schema_problem() {
    let lint = sendrook_spec::lint(USERS_SPEC);
    assert!(schema_problems(&lint).is_empty(), "{lint:?}");
}

#[test]
fn ac07_f_unsupported_versions_are_one_problem_at_the_version_key() {
    let text = PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1);
    for (text, key, version) in [
        (text.as_str(), "openapi", "3.2.0"),
        (PETS_SWAGGER2, "swagger", "2.0"),
    ] {
        let lint = sendrook_spec::lint(text);
        assert_eq!(lint.version.as_deref(), Some(version));
        assert_eq!((lint.paths, lint.operations), (0, 0));
        assert_eq!(lint.problems.len(), 1, "{lint:?}");
        let p = &lint.problems[0];
        assert_eq!(
            (p.code.as_str(), p.severity, p.line),
            ("spec.version_unsupported", SpecSeverity::Error, 1)
        );
        assert_eq!(path(p), [key]);
        assert_eq!(p.args, args(&[("version", version)]));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn ac12_b_engine_lint_runs_off_the_runtime() {
    let fx = fx(&[]).await;
    let lint = fx.engine.spec_lint(big_spec(1600));
    tokio::pin!(lint);
    let slept_first = tokio::select! {
        biased;
        _ = &mut lint => false,
        _ = tokio::time::sleep(Duration::from_millis(10)) => true,
    };
    assert!(slept_first, "the lint blocked the runtime");
    let lint = lint.await.unwrap();
    assert_eq!((lint.paths, lint.operations), (1600, 3200));
}
