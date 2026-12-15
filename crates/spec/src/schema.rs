//! Validation against the official OpenAPI schemas.

use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::OnceLock;

use boon::{Compiler, ErrorKind, InstanceToken, SchemaIndex, Schemas, UrlLoader, ValidationError};
use serde_json::Value;

/// OpenAPI dialect of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    V30,
    V31,
}

/// One reduced schema error at `pointer`.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaIssue {
    pub pointer: String,
    pub code: &'static str,
    pub args: BTreeMap<String, String>,
}

const V30_URL: &str = "https://spec.openapis.org/oas/3.0/schema/2024-10-18";
const V31_URL: &str = "https://spec.openapis.org/oas/3.1/schema-base/2025-09-15";

/// Embedded schemas by their `$id`; the 3.1 base schema refers to the other three.
const RESOURCES: [(&str, &str); 5] = [
    (V30_URL, include_str!("../schemas/oas-3.0.json")),
    (V31_URL, include_str!("../schemas/schema-base.json")),
    (
        "https://spec.openapis.org/oas/3.1/schema/2025-09-15",
        include_str!("../schemas/schema.json"),
    ),
    (
        "https://spec.openapis.org/oas/3.1/dialect/2024-11-10",
        include_str!("../schemas/dialect.json"),
    ),
    (
        "https://spec.openapis.org/oas/3.1/meta/2024-11-10",
        include_str!("../schemas/meta.json"),
    ),
];

/// Codes in the order a pointer with several leaves picks from.
const CODES: [&str; 8] = [
    "spec.schema_required",
    "spec.schema_unknown_field",
    "spec.schema_type",
    "spec.schema_enum",
    "spec.schema_empty",
    "spec.schema_pattern",
    "spec.schema_format",
    "spec.schema_invalid",
];

/// Refuses every URL: the schemas are embedded, nothing is read from disk or network.
struct NoLoader;

impl UrlLoader for NoLoader {
    fn load(&self, url: &str) -> Result<Value, Box<dyn std::error::Error>> {
        Err(format!("{url} is not embedded").into())
    }
}

struct Compiled {
    schemas: Schemas,
    v30: SchemaIndex,
    v31: SchemaIndex,
}

#[expect(
    clippy::expect_used,
    reason = "built-in schemas are compile-time constants, pinned by tests"
)]
fn compiled() -> &'static Compiled {
    static COMPILED: OnceLock<Compiled> = OnceLock::new();
    COMPILED.get_or_init(|| {
        let mut compiler = Compiler::new();
        compiler.use_loader(Box::new(NoLoader));
        for (url, text) in RESOURCES {
            let json = serde_json::from_str(text).expect("embedded schema is JSON");
            compiler
                .add_resource(url, json)
                .expect("embedded schema is registered once");
        }
        let mut schemas = Schemas::new();
        let mut compile = |url| {
            compiler
                .compile(url, &mut schemas)
                .expect("embedded schema compiles")
        };
        let (v30, v31) = (compile(V30_URL), compile(V31_URL));
        Compiled { schemas, v30, v31 }
    })
}

/// Schema errors of `root`, at most one per pointer.
pub fn validate(root: &Value, version: Dialect) -> Vec<SchemaIssue> {
    let c = compiled();
    let index = match version {
        Dialect::V30 => c.v30,
        Dialect::V31 => c.v31,
    };
    let Err(error) = c.schemas.validate(root, index) else {
        return vec![];
    };
    let mut leaves = Vec::new();
    collect_leaves(&error, &mut leaves);
    reduce(root, &leaves)
}

fn collect_leaves<'a, 's, 'v>(
    e: &'a ValidationError<'s, 'v>,
    out: &mut Vec<&'a ValidationError<'s, 'v>>,
) {
    if e.causes.is_empty() {
        out.push(e);
    } else {
        for c in &e.causes {
            collect_leaves(c, out);
        }
    }
}

/// Leaves that only say "some branch failed" or "this is not a `$ref`".
fn is_noise(kind: &ErrorKind<'_, '_>) -> bool {
    match kind {
        ErrorKind::Required { want } => want.as_slice() == ["$ref"],
        ErrorKind::Group | ErrorKind::OneOf(_) | ErrorKind::AnyOf => true,
        _ => false,
    }
}

/// Steps 1–3 of the reducer: drop noise, keep only the deepest leaves, one issue per pointer
/// (the `property` lists of one pointer merge alphabetically).
fn reduce(root: &Value, leaves: &[&ValidationError<'_, '_>]) -> Vec<SchemaIssue> {
    let mut kept: Vec<_> = leaves.iter().filter(|e| !is_noise(&e.kind)).collect();
    if kept.is_empty() {
        kept = leaves.iter().collect();
    }
    let issues: Vec<SchemaIssue> = kept.iter().map(|e| issue(root, e)).collect();
    let mut by_pointer: BTreeMap<&str, Vec<&SchemaIssue>> = BTreeMap::new();
    for i in &issues {
        by_pointer.entry(&i.pointer).or_default().push(i);
    }
    // The first pointer sorting at or after `p/` is under `p` when any pointer is.
    let deeper = |p: &str| {
        let child = format!("{p}/");
        by_pointer
            .range::<str, _>((Bound::Included(child.as_str()), Bound::Unbounded))
            .next()
            .is_some_and(|(q, _)| q.starts_with(&child))
    };
    by_pointer
        .iter()
        .filter(|(p, _)| !deeper(p))
        .filter_map(|(_, same)| {
            let rank = |i: &&&SchemaIssue| CODES.iter().position(|c| *c == i.code);
            let first = same.iter().min_by_key(|i| rank(i).unwrap_or(CODES.len()))?;
            let mut picked = SchemaIssue::clone(first);
            let code = picked.code;
            if matches!(code, "spec.schema_required" | "spec.schema_unknown_field") {
                let mut props: Vec<&str> = same
                    .iter()
                    .filter(|i| i.code == code)
                    .flat_map(|i| i.args["property"].split(", "))
                    .collect();
                props.sort_unstable();
                props.dedup();
                picked.args.insert("property".into(), props.join(", "));
            }
            Some(picked)
        })
        .collect()
}

fn issue(root: &Value, e: &ValidationError<'_, '_>) -> SchemaIssue {
    let mut pointer = e.instance_location.to_string();
    let list = |names: &mut dyn Iterator<Item = &str>| {
        let mut names: Vec<&str> = names.collect();
        names.sort_unstable();
        names.join(", ")
    };
    // 3.1 rejects a member through `unevaluatedProperties: false`: report it on its map.
    if let (ErrorKind::FalseSchema, Some(InstanceToken::Prop(name))) =
        (&e.kind, e.instance_location.tokens.last())
    {
        pointer.truncate(pointer.rfind('/').unwrap_or(0));
        return SchemaIssue {
            pointer,
            code: "spec.schema_unknown_field",
            args: BTreeMap::from([("property".to_owned(), name.to_string())]),
        };
    }
    let (code, args): (&'static str, Vec<(&str, String)>) = match &e.kind {
        ErrorKind::Required { want } => (
            "spec.schema_required",
            vec![("property", list(&mut want.iter().copied()))],
        ),
        ErrorKind::AdditionalProperties { got } => (
            "spec.schema_unknown_field",
            vec![("property", list(&mut got.iter().map(|p| p.as_ref())))],
        ),
        ErrorKind::Type { want, .. } => {
            let got = match root.pointer(&pointer) {
                Some(Value::Number(n)) if n.is_i64() || n.is_u64() => "integer".to_owned(),
                Some(v) => json_type(v).to_owned(),
                None => String::new(),
            };
            let want: Vec<String> = want.iter().map(|t| t.to_string()).collect();
            (
                "spec.schema_type",
                vec![("want", want.join(", ")), ("got", got)],
            )
        }
        ErrorKind::Enum { want } => ("spec.schema_enum", vec![("allowed", values(want))]),
        ErrorKind::Const { want } => (
            "spec.schema_enum",
            vec![("allowed", values(std::slice::from_ref(*want)))],
        ),
        ErrorKind::MinProperties { .. }
        | ErrorKind::MinItems { .. }
        | ErrorKind::MinLength { .. } => ("spec.schema_empty", vec![]),
        ErrorKind::Pattern { want, .. } => {
            ("spec.schema_pattern", vec![("pattern", (*want).to_owned())])
        }
        ErrorKind::Format { want, .. } => {
            ("spec.schema_format", vec![("format", (*want).to_owned())])
        }
        kind => (
            "spec.schema_invalid",
            vec![("keyword", keyword(kind).to_owned())],
        ),
    };
    SchemaIssue {
        pointer,
        code,
        args: args.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
    }
}

fn json_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Allowed values as written in JSON, separated by `, `.
fn values(want: &[Value]) -> String {
    want.iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// JSON Schema keyword behind an error kind without its own code.
fn keyword(kind: &ErrorKind<'_, '_>) -> &'static str {
    match kind {
        ErrorKind::FalseSchema => "false",
        ErrorKind::PropertyName { .. } => "propertyNames",
        ErrorKind::Reference { kw, .. } => kw,
        ErrorKind::RefCycle { .. } => "$ref",
        ErrorKind::MaxProperties { .. } => "maxProperties",
        ErrorKind::Dependency { .. } => "dependencies",
        ErrorKind::DependentRequired { .. } => "dependentRequired",
        ErrorKind::MaxItems { .. } => "maxItems",
        ErrorKind::Contains => "contains",
        ErrorKind::MinContains { .. } => "minContains",
        ErrorKind::MaxContains { .. } => "maxContains",
        ErrorKind::UniqueItems { .. } => "uniqueItems",
        ErrorKind::AdditionalItems { .. } => "additionalItems",
        ErrorKind::MaxLength { .. } => "maxLength",
        ErrorKind::ContentEncoding { .. } => "contentEncoding",
        ErrorKind::ContentMediaType { .. } => "contentMediaType",
        ErrorKind::ContentSchema => "contentSchema",
        ErrorKind::Minimum { .. } => "minimum",
        ErrorKind::Maximum { .. } => "maximum",
        ErrorKind::ExclusiveMinimum { .. } => "exclusiveMinimum",
        ErrorKind::ExclusiveMaximum { .. } => "exclusiveMaximum",
        ErrorKind::MultipleOf { .. } => "multipleOf",
        ErrorKind::Not => "not",
        ErrorKind::AllOf => "allOf",
        _ => "schema",
    }
}

#[cfg(test)]
mod tests;
