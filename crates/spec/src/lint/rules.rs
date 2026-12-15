//! The lint rules: one function each, run in `RULES` order.

use std::collections::{HashMap, HashSet};

use sendrook_import::openapi::{OperationRef, RefIssue, operation_key, refs, resolve};
use sendrook_model::SpecSeverity;
use serde_json::Value;

use super::Found;

type Rule = fn(&Value, &[OperationRef<'_>]) -> Vec<Found>;

pub(super) const RULES: &[Rule] = &[
    broken_refs,
    operation_responses,
    response_description,
    summary_capital,
    operation_id_unique,
    path_params,
    path_declarations,
    path_not_ambiguous,
    operation_success_response,
    operation_id,
    operation_tag_defined,
    api_servers,
    unused_component,
    path_trailing_slash,
    info_description,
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

/// `operation-operationId-unique`: an operation ID already used by an earlier operation, at
/// the later one's `operationId` key.
fn operation_id_unique(_: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    let mut first: HashMap<&str, String> = HashMap::new();
    let mut out = vec![];
    for op in ops {
        let Some(id) = op.op.get("operationId").and_then(Value::as_str) else {
            continue;
        };
        match first.get(id) {
            Some(earlier) => out.push(Found::new(
                "operation-operationId-unique",
                "spec.operation_id_duplicate",
                SpecSeverity::Error,
                format!("{}/operationId", op.pointer),
                &[("id", id), ("first", earlier)],
            )),
            None => {
                first.insert(id, operation_key(op.method, &op.path));
            }
        }
    }
    out
}

/// `path-params`: a template parameter no `in: path` parameter declares (at the operation),
/// and an `in: path` parameter missing from the template or not `required: true` (at the
/// parameter). Path item parameters are checked once, with the first operation of the item.
fn path_params(root: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    let mut out = vec![];
    for (i, op) in ops.iter().enumerate() {
        let key = operation_key(op.method, &op.path);
        let item_pointer = format!("/paths/{}", escape(&op.path));
        let item_params = root
            .pointer(&item_pointer)
            .map(|item| path_parameters(root, item, &item_pointer))
            .unwrap_or_default();
        let op_params = path_parameters(root, op.op, &op.pointer);
        let template = template_names(&op.path);
        for name in &template {
            if !item_params
                .iter()
                .chain(&op_params)
                .any(|(_, n, _)| n == name)
            {
                out.push(Found::new(
                    "path-params",
                    "spec.path_param_undeclared",
                    SpecSeverity::Error,
                    op.pointer.clone(),
                    &[("param", name), ("operation", &key)],
                ));
            }
        }
        let first_of_item = i == 0 || ops[i - 1].path != op.path;
        let own = op_params
            .iter()
            .chain(item_params.iter().filter(|_| first_of_item));
        for (pointer, name, param) in own {
            let mut report = |code| {
                out.push(Found::new(
                    "path-params",
                    code,
                    SpecSeverity::Error,
                    pointer.clone(),
                    &[("param", name), ("operation", &key)],
                ));
            };
            if !template.contains(name) {
                report("spec.path_param_unused");
            }
            if param.get("required") != Some(&Value::Bool(true)) {
                report("spec.path_param_not_required");
            }
        }
    }
    out
}

/// The `in: path` parameters of `node` (`$ref`s followed): (pointer, name, parameter).
fn path_parameters<'a>(
    root: &'a Value,
    node: &'a Value,
    base: &str,
) -> Vec<(String, &'a str, &'a Value)> {
    let Some(params) = node.get("parameters").and_then(Value::as_array) else {
        return vec![];
    };
    params
        .iter()
        .enumerate()
        .filter_map(|(i, param)| {
            let param = match param.get("$ref").and_then(Value::as_str) {
                Some(reference) => resolve(root, reference).ok()?,
                None => param,
            };
            if param.get("in").and_then(Value::as_str) != Some("path") {
                return None;
            }
            let name = param.get("name")?.as_str()?;
            Some((format!("{base}/parameters/{i}"), name, param))
        })
        .collect()
}

/// The non-empty `{name}` parameters of a path template.
fn template_names(path: &str) -> Vec<&str> {
    path.split('{')
        .skip(1)
        .filter_map(|s| s.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty())
        .collect()
}

/// The keys of `paths`.
fn path_keys(root: &Value) -> impl Iterator<Item = &String> {
    root.get("paths")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|paths| paths.keys())
}

/// A finding about a path, at its key.
fn path_found(
    rule: &'static str,
    code: &'static str,
    severity: SpecSeverity,
    path: &str,
    args: &[(&str, &str)],
) -> Found {
    Found::new(
        rule,
        code,
        severity,
        format!("/paths/{}", escape(path)),
        args,
    )
}

/// `path-declarations-must-exist`: a path with an empty `{}` parameter.
fn path_declarations(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    path_keys(root)
        .filter(|path| path.contains("{}"))
        .map(|path| {
            path_found(
                "path-declarations-must-exist",
                "spec.path_param_empty",
                SpecSeverity::Error,
                path,
                &[("path", path)],
            )
        })
        .collect()
}

/// `path-not-ambiguous`: a path matching the same URLs as an earlier one (same segments,
/// templated where the other is templated), at the later path.
fn path_not_ambiguous(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    // Two paths are ambiguous exactly when they agree after every templated segment
    // becomes `{}`, so the first path of each key is the earlier one a later path matches.
    let mut first: HashMap<String, &str> = HashMap::new();
    path_keys(root)
        .filter_map(|path| {
            let key = path
                .split('/')
                .map(|s| if s.contains('{') { "{}" } else { s })
                .collect::<Vec<_>>()
                .join("/");
            let other = *first.entry(key).or_insert(path);
            if other == path.as_str() {
                return None;
            }
            Some(path_found(
                "path-not-ambiguous",
                "spec.path_ambiguous",
                SpecSeverity::Error,
                path,
                &[("path", path), ("other", other)],
            ))
        })
        .collect()
}

/// `operation-success-response`: responses without a 2xx or 3xx status, at the `responses`
/// key; an operation `operation-responses` reports is left to it.
fn operation_success_response(_: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    ops.iter()
        .filter(|op| {
            op.op
                .get("responses")
                .and_then(Value::as_object)
                .is_some_and(|r| {
                    !r.is_empty() && !r.keys().any(|s| s.starts_with('2') || s.starts_with('3'))
                })
        })
        .map(|op| {
            let key = operation_key(op.method, &op.path);
            let mut f = Found::new(
                "operation-success-response",
                "spec.operation_no_success",
                SpecSeverity::Warning,
                op.pointer.clone(),
                &[("operation", &key)],
            );
            f.at.push_str("/responses");
            f
        })
        .collect()
}

/// `operation-operationId`: an operation without an operation ID, at its method key.
fn operation_id(_: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    ops.iter()
        .filter(|op| {
            op.op
                .get("operationId")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        })
        .map(|op| {
            let key = operation_key(op.method, &op.path);
            Found::new(
                "operation-operationId",
                "spec.operation_id_missing",
                SpecSeverity::Warning,
                op.pointer.clone(),
                &[("operation", &key)],
            )
        })
        .collect()
}

/// `operation-tag-defined`: an operation tag missing from the top-level `tags`, at the tag.
fn operation_tag_defined(root: &Value, ops: &[OperationRef<'_>]) -> Vec<Found> {
    let defined: HashSet<&str> = root
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tag| tag.get("name")?.as_str())
        .collect();
    ops.iter()
        .flat_map(|op| {
            let tags = op.op.get("tags").and_then(Value::as_array);
            tags.into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, tag)| Some((i, tag.as_str()?)))
                .filter(|(_, tag)| !defined.contains(tag))
                .map(move |(i, tag)| {
                    Found::new(
                        "operation-tag-defined",
                        "spec.tag_undefined",
                        SpecSeverity::Warning,
                        format!("{}/tags/{i}", op.pointer),
                        &[("tag", tag)],
                    )
                })
        })
        .collect()
}

/// `oas3-api-servers`: no `servers` (or an empty list), at the `openapi` key.
fn api_servers(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    let none = root
        .get("servers")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);
    if !none {
        return vec![];
    }
    let mut f = Found::new(
        "oas3-api-servers",
        "spec.no_servers",
        SpecSeverity::Warning,
        String::new(),
        &[],
    );
    f.at = "/openapi".to_owned();
    vec![f]
}

/// The component kinds a `$ref` can point to.
const COMPONENT_KINDS: &[&str] = &[
    "schemas",
    "responses",
    "parameters",
    "examples",
    "requestBodies",
    "headers",
    "links",
    "callbacks",
    "pathItems",
];

/// `oas3-unused-component`: a component no `$ref` of the document points to (or into).
fn unused_component(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    fn collect<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
        match value {
            Value::Object(map) => {
                if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
                    out.push(reference);
                }
                map.values().for_each(|v| collect(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| collect(v, out)),
            _ => {}
        }
    }
    let Some(components) = root.get("components").and_then(Value::as_object) else {
        return vec![];
    };
    let mut references = vec![];
    collect(root, &mut references);
    let mut out = vec![];
    for kind in COMPONENT_KINDS {
        let Some(entries) = components.get(*kind).and_then(Value::as_object) else {
            continue;
        };
        for name in entries.keys() {
            let pointer = format!("/components/{kind}/{}", escape(name));
            let target = format!("#{pointer}");
            let used = references.iter().any(|r| {
                r.strip_prefix(target.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            });
            if !used {
                out.push(Found::new(
                    "oas3-unused-component",
                    "spec.component_unused",
                    SpecSeverity::Warning,
                    pointer,
                    &[("name", name)],
                ));
            }
        }
    }
    out
}

/// `path-keys-no-trailing-slash`: a path (other than `/`) ending with `/`.
fn path_trailing_slash(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    path_keys(root)
        .filter(|path| path.len() > 1 && path.ends_with('/'))
        .map(|path| {
            path_found(
                "path-keys-no-trailing-slash",
                "spec.path_trailing_slash",
                SpecSeverity::Warning,
                path,
                &[("path", path)],
            )
        })
        .collect()
}

/// `info-description` (hint): an `info` object without a description, at the `info` key.
fn info_description(root: &Value, _: &[OperationRef<'_>]) -> Vec<Found> {
    let Some(info) = root.get("info").filter(|info| info.is_object()) else {
        return vec![];
    };
    if info
        .get("description")
        .and_then(Value::as_str)
        .is_some_and(|d| !d.is_empty())
    {
        return vec![];
    }
    vec![Found::new(
        "info-description",
        "spec.info_no_description",
        SpecSeverity::Hint,
        "/info".to_owned(),
        &[],
    )]
}

/// `key` as one JSON pointer segment.
fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}
