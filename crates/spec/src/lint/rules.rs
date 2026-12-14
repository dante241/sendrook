//! The lint rules: one function each, run in `RULES` order.

use sendrook_import::openapi::{OperationRef, RefIssue, operation_key, refs};
use sendrook_model::SpecSeverity;
use serde_json::Value;

use super::Found;

type Rule = fn(&Value, &[OperationRef<'_>]) -> Vec<Found>;

pub(super) const RULES: &[Rule] = &[
    broken_refs,
    operation_responses,
    response_description,
    summary_capital,
];

/// `ref-unresolved` / `ref-cycle` / `ref-external`, at the `$ref` key of the node holding it.
fn broken_refs(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    refs(root)
        .into_iter()
        .map(|(pointer, reference, issue)| {
            let (rule, code, severity) = match issue {
                RefIssue::Missing => ("ref-unresolved", "spec.ref_missing", SpecSeverity::Error),
                RefIssue::Cycle => ("ref-cycle", "spec.ref_cycle", SpecSeverity::Error),
                RefIssue::External => ("ref-external", "spec.ref_external", SpecSeverity::Warning),
            };
            let mut f = Found::new(rule, code, severity, pointer, &[("ref", &reference)]);
            f.at.push_str("/$ref");
            f
        })
        .collect()
}

/// `operation-responses`: an operation without any response, at its `responses` key.
fn operation_responses(_: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    ops.iter()
        .filter(|op| {
            op.op
                .get("responses")
                .and_then(Value::as_object)
                .is_none_or(|r| r.is_empty())
        })
        .map(|op| {
            let key = operation_key(op.method, &op.path);
            let mut f = Found::new(
                "operation-responses",
                "spec.operation_no_responses",
                SpecSeverity::Error,
                op.pointer.clone(),
                &[("operation", &key)],
            );
            f.at.push_str("/responses");
            f
        })
        .collect()
}

/// `response-description`: an operation or component response (not a `$ref`) without
/// `description`; a response that is not an object counts as missing it.
fn response_description(root: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    let operation_responses = ops.iter().filter_map(|op| {
        let responses = op.op.get("responses")?.as_object()?;
        Some((format!("{}/responses", op.pointer), responses))
    });
    let components = root
        .pointer("/components/responses")
        .and_then(Value::as_object)
        .map(|r| ("/components/responses".to_owned(), r));
    operation_responses
        .chain(components)
        .flat_map(|(base, responses)| {
            responses
                .iter()
                .filter(|(name, response)| {
                    !name.starts_with("x-")
                        && response.get("$ref").is_none()
                        && response.get("description").is_none()
                })
                .map(move |(name, _)| {
                    Found::new(
                        "response-description",
                        "spec.response_no_description",
                        SpecSeverity::Warning,
                        format!("{base}/{}", escape(name)),
                        &[],
                    )
                })
        })
        .collect()
}

/// `summary-capital`: a summary starting with a lowercase letter.
fn summary_capital(_: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    ops.iter()
        .filter(|op| {
            op.op
                .get("summary")
                .and_then(Value::as_str)
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_lowercase)
        })
        .map(|op| {
            let key = operation_key(op.method, &op.path);
            Found::new(
                "summary-capital",
                "spec.summary_lowercase",
                SpecSeverity::Warning,
                format!("{}/summary", op.pointer),
                &[("operation", &key)],
            )
        })
        .collect()
}

/// `key` as one JSON pointer segment.
fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}
