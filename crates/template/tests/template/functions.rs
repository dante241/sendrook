//! Plugin template functions `{{$<ns>.<fn>}}` in resolve and references (M11B).

use std::collections::BTreeMap;

use sendrook_model::{TemplateIssue, VarScopes, Variables};
use sendrook_template::{DynamicVar, References, TemplateValues, analyze, references, resolve};

use super::{request, with_code};

const FN_URL: &str = "https://s.test/fn?a={{$faker.name}}&b={{$faker.name}}";

/// Send-style resolve with a dynamic source and the given function source.
fn resolve_with(
    url: &str,
    mut functions: Option<impl FnMut(&str) -> Option<String>>,
) -> (String, Vec<TemplateIssue>) {
    let env = Variables::new();
    let resp = BTreeMap::new();
    let mut dynamic = |d: DynamicVar| format!("{d:?}");
    let mut values = TemplateValues {
        dynamic: Some(&mut dynamic),
        process_env: &env,
        responses: &resp,
        functions: functions
            .as_mut()
            .map(|f| f as &mut dyn FnMut(&str) -> Option<String>),
    };
    let out = resolve(&request(url), &VarScopes::default(), &mut values);
    (out.request.url, out.issues)
}

#[test]
fn ac26_a_references_list_each_function_occurrence_without_dollar() {
    let refs = references(&request(FN_URL), &VarScopes::default());
    assert_eq!(refs.functions, vec!["faker.name", "faker.name"]);
    assert!(References::default().functions.is_empty());
}

#[test]
fn ac26_b_resolve_calls_functions_in_order_and_substitutes() {
    let mut calls = Vec::new();
    let mut answers = ["v1", "v2"].into_iter();
    let mut source = |name: &str| {
        calls.push(name.to_string());
        answers.next().map(str::to_string)
    };
    let (url, issues) = resolve_with(FN_URL, Some(&mut source));
    assert_eq!(url, "https://s.test/fn?a=v1&b=v2");
    assert_eq!(calls, vec!["faker.name", "faker.name"]);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn ac26_b_none_answer_keeps_token_without_issue() {
    let (url, issues) = resolve_with(FN_URL, Some(|_: &str| None));
    assert_eq!(url, FN_URL);
    assert!(
        with_code(&issues, "template.unknown_dynamic").is_empty(),
        "{issues:?}"
    );
}

#[test]
fn ac26_b_absent_source_keeps_token_without_issue() {
    let (url, issues) = resolve_with(FN_URL, None::<fn(&str) -> Option<String>>);
    assert_eq!(url, FN_URL);
    assert!(
        with_code(&issues, "template.unknown_dynamic").is_empty(),
        "{issues:?}"
    );
}

#[test]
fn ac26_c_analyze_accepts_function_but_flags_unknown_dynamic() {
    let fn_issues = analyze(
        &request("https://s.test/?a={{$faker.name}}"),
        &VarScopes::default(),
    );
    assert!(fn_issues.is_empty(), "{fn_issues:?}");

    let nope = analyze(
        &request("https://s.test/?a={{$nope}}"),
        &VarScopes::default(),
    );
    assert_eq!(
        with_code(&nope, "template.unknown_dynamic").len(),
        1,
        "{nope:?}"
    );
}
