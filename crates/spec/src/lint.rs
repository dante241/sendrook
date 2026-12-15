//! Lint of a spec text: schema check plus the fixed rule set.

mod rules;

use std::collections::{BTreeMap, BTreeSet};

use sendrook_import::openapi::{decode, operations};
use sendrook_model::{SpecLint, SpecProblem, SpecSeverity};
use serde_json::Value;

use crate::SpecError;
use crate::map::{LineMap, Position};
use crate::schema;

/// A problem before its position is looked up.
struct Found {
    rule: &'static str,
    code: &'static str,
    severity: SpecSeverity,
    /// JSON pointer of `SpecProblem.path`.
    path: String,
    /// JSON pointer of the key the problem is shown at.
    at: String,
    args: BTreeMap<String, String>,
}

impl Found {
    /// A problem shown at the key of its own `path`.
    fn new(
        rule: &'static str,
        code: &'static str,
        severity: SpecSeverity,
        path: String,
        args: &[(&str, &str)],
    ) -> Found {
        Found {
            rule,
            code,
            severity,
            at: path.clone(),
            path,
            args: args
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }
}

/// Lint result of `text`.
pub fn lint(text: &str) -> SpecLint {
    let (root, dialect) = match crate::parse(text) {
        Ok(parsed) => parsed,
        Err(e) => return unusable(text, &e),
    };
    let ops = operations(&root);
    let mut found: Vec<Found> = rules::RULES
        .iter()
        .flat_map(|rule| rule(&root, &ops))
        .collect();
    let flagged: BTreeSet<&str> = found.iter().map(|f| f.at.as_str()).collect();
    let schema_issues: Vec<Found> = schema::validate(&root, dialect)
        .into_iter()
        .filter(|issue| !has_flagged_ancestor(&issue.pointer, &flagged))
        .map(|issue| Found {
            rule: "oas3-schema",
            code: issue.code,
            severity: SpecSeverity::Error,
            path: issue.pointer.clone(),
            at: issue.pointer,
            args: issue.args,
        })
        .collect();
    found.extend(schema_issues);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let paths = root
        .get("paths")
        .and_then(Value::as_object)
        .map_or(0, |p| p.len());
    let map = (!found.is_empty()).then(|| LineMap::new(text));
    let problems = found
        .into_iter()
        .map(|f| {
            let at = map.as_ref().map_or(START, |m| m.position(&f.at));
            problem(f, at)
        })
        .collect();
    finish(
        Some(version_of(&root)),
        count(paths),
        count(ops.len()),
        problems,
    )
}

const START: Position = Position {
    line: 1,
    column: 1,
    end_line: 1,
    end_column: 1,
};

/// The single problem of a text `parse` refuses.
fn unusable(text: &str, e: &SpecError) -> SpecLint {
    let (version, problem) = match e {
        SpecError::Syntax { line, column } => {
            let at = Position {
                line: *line,
                column: *column,
                end_line: *line,
                end_column: *column,
            };
            (None, error_problem("parse", e, String::new(), at))
        }
        SpecError::VersionUnsupported { version } => {
            // `parse` checks `swagger` before `openapi`.
            let swagger = decode(text.as_bytes())
                .ok()
                .is_some_and(|v| v.get("swagger").is_some());
            let key = if swagger { "/swagger" } else { "/openapi" };
            let at = LineMap::new(text).position(key);
            let problem = error_problem("version", e, key.to_owned(), at);
            (Some(version.clone()), problem)
        }
        _ => (None, error_problem("version", e, String::new(), START)),
    };
    finish(version, 0, 0, vec![problem])
}

fn error_problem(rule: &'static str, e: &SpecError, path: String, at: Position) -> SpecProblem {
    let found = Found {
        rule,
        code: e.code(),
        severity: SpecSeverity::Error,
        at: path.clone(),
        path,
        args: e.args(),
    };
    problem(found, at)
}

fn finish(
    version: Option<String>,
    paths: u32,
    operations: u32,
    mut problems: Vec<SpecProblem>,
) -> SpecLint {
    problems.sort_by(|a, b| (a.line, a.column, &a.rule).cmp(&(b.line, b.column, &b.rule)));
    let count = |s: SpecSeverity| {
        u32::try_from(problems.iter().filter(|p| p.severity == s).count()).unwrap_or(u32::MAX)
    };
    SpecLint {
        version,
        paths,
        operations,
        errors: count(SpecSeverity::Error),
        warnings: count(SpecSeverity::Warning),
        hints: count(SpecSeverity::Hint),
        problems,
    }
}

fn problem(f: Found, at: Position) -> SpecProblem {
    SpecProblem {
        rule: f.rule.to_owned(),
        code: f.code.to_owned(),
        severity: f.severity,
        path: segments(&f.path),
        line: at.line,
        column: at.column,
        end_line: at.end_line,
        end_column: at.end_column,
        message: message(f.code, &f.args),
        args: f.args,
    }
}

/// Whether `pointer` is one of `flagged` or lies below one: one set lookup per ancestor of
/// `pointer`, the prefixes ending before each `/`.
fn has_flagged_ancestor(pointer: &str, flagged: &BTreeSet<&str>) -> bool {
    pointer
        .match_indices('/')
        .filter_map(|(i, _)| pointer.get(..i))
        .chain([pointer])
        .any(|base| flagged.contains(base))
}

/// The unescaped segments of a JSON pointer.
fn segments(pointer: &str) -> Vec<String> {
    pointer
        .split('/')
        .skip(1)
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .collect()
}

fn version_of(root: &Value) -> String {
    match &root["openapi"] {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The English text of `code` with its args filled in (CLI and log fallback).
fn message(code: &str, args: &BTreeMap<String, String>) -> String {
    let template = match code {
        "spec.syntax" => "Syntax error at line { $line }, column { $column }",
        "spec.not_openapi" => "Not an OpenAPI document",
        "spec.version_unsupported" => "OpenAPI version { $version } is not supported",
        "spec.schema_required" => "Missing required field { $property }",
        "spec.schema_unknown_field" => "Unknown field { $property }",
        "spec.schema_type" => "Expected { $want }, found { $got }",
        "spec.schema_enum" => "Value must be one of { $allowed }",
        "spec.schema_empty" => "Must not be empty",
        "spec.schema_pattern" => "Value does not match { $pattern }",
        "spec.schema_format" => "Value is not a valid { $format }",
        "spec.schema_invalid" => "Invalid value ({ $keyword })",
        "spec.operation_no_responses" => "Operation must define at least one response",
        "spec.ref_missing" => "Reference { $ref } does not resolve",
        "spec.ref_cycle" => "Reference { $ref } loops back to itself",
        "spec.ref_external" => "External reference { $ref } is not followed",
        "spec.operation_id_duplicate" => "Operation ID { $id } is also used by { $first }",
        "spec.path_param_undeclared" => {
            "Path parameter { $param } is not declared in { $operation }"
        }
        "spec.path_param_unused" => "Parameter { $param } is not in the path of { $operation }",
        "spec.path_param_not_required" => "Path parameter { $param } must be required",
        "spec.path_param_empty" => "Path { $path } has an empty parameter",
        "spec.path_ambiguous" => "Path { $path } is ambiguous with { $other }",
        "spec.operation_no_success" => "{ $operation } has no success response",
        "spec.response_no_description" => "Response is missing a description",
        "spec.summary_lowercase" => "Summary should start with a capital letter",
        "spec.operation_id_missing" => "{ $operation } has no operation ID",
        "spec.tag_undefined" => "Tag { $tag } is not defined",
        "spec.no_servers" => "No servers are defined",
        "spec.component_unused" => "Component { $name } is never used",
        "spec.path_trailing_slash" => "Path { $path } ends with a slash",
        "spec.info_no_description" => "The API has no description",
        other => other,
    };
    args.iter().fold(template.to_owned(), |text, (k, v)| {
        text.replace(&format!("{{ ${k} }}"), v)
    })
}

#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
