//! OpenAPI 3.0 / 3.1 documents: every response schema compiled up front, then the one
//! answering a response picked by method, path, status and media type.

use boon::{Compiler, Draft, SchemaIndex, Schemas};
use sendrook_model::Diagnostic;
use serde_json::{Map, Value};

use super::schema::Exchange;

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// Media keys tried after the response's own `Content-Type`.
const MEDIA_FALLBACKS: [&str; 3] = ["application/json", "application/*+json", "*/*"];

/// The operations of a document.
pub(super) struct Spec {
    /// Path segments of `servers[0].url`, dropped from a request path before matching.
    base: Vec<String>,
    operations: Vec<Operation>,
}

struct Operation {
    method: String,
    /// Path template segments; `{…}` ones match any segment.
    segments: Vec<String>,
    /// Status key (`200`, `4XX`, `default`) and its media types, `None` without `content`.
    responses: Vec<(String, Option<Media<SchemaIndex>>)>,
}

/// Media type keys of a response with their schema (index, or pointer before compiling).
type Media<T> = Vec<(String, T)>;

/// Draft of the document's schemas: 4 for OpenAPI 3.0, 2020-12 for 3.1, `None` for
/// any other document (Swagger 2.0 included).
pub(super) fn draft(doc: &Value) -> Option<Draft> {
    let version = match doc.get("openapi")? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if version.starts_with("3.0") {
        Some(Draft::V4)
    } else if version.starts_with("3.1") {
        Some(Draft::V2020_12)
    } else {
        None
    }
}

/// Compiles every response schema of `doc` (located at `url`) into `schemas`; a 3.0
/// document (draft 4) first has its `nullable` types rewritten to `[T, "null"]`.
pub(super) fn compile(
    compiler: &mut Compiler,
    url: &str,
    mut doc: Value,
    draft: Draft,
    schemas: &mut Schemas,
) -> Result<Spec, String> {
    if matches!(draft, Draft::V4) {
        nullable(&mut doc);
    }
    compiler.set_default_draft(draft);
    let base = (doc.pointer("/servers/0/url").and_then(Value::as_str))
        .map(|u| segments(server_path(u)))
        .unwrap_or_default();
    let mut found = Vec::new();
    let paths = doc.get("paths").and_then(Value::as_object);
    for (path, item) in paths.into_iter().flatten() {
        for (method, op) in item.as_object().into_iter().flatten() {
            if !METHODS.contains(&method.as_str()) {
                continue;
            }
            let responses = op.get("responses").and_then(Value::as_object);
            let responses = (responses.into_iter().flatten())
                .map(|(status, r)| {
                    let at = ["paths", path, method, "responses", status, "content"];
                    (status.clone(), media(r, &at))
                })
                .collect::<Vec<_>>();
            found.push((method.clone(), segments(path), responses));
        }
    }
    compiler.add_resource(url, doc).map_err(|e| e.to_string())?;
    let mut operations = Vec::with_capacity(found.len());
    for (method, segments, responses) in found {
        let mut compiled = Vec::with_capacity(responses.len());
        for (status, content) in responses {
            let content = match content {
                Some(list) => Some(
                    (list.into_iter())
                        .map(|(m, ptr)| {
                            let index = compiler.compile(&format!("{url}#{ptr}"), schemas);
                            Ok((m, index.map_err(|e| e.to_string())?))
                        })
                        .collect::<Result<Vec<_>, String>>()?,
                ),
                None => None,
            };
            compiled.push((status, content));
        }
        operations.push(Operation {
            method,
            segments,
            responses: compiled,
        });
    }
    Ok(Spec { base, operations })
}

/// The media types of response `r` having a schema, with the pointer of that schema
/// (`at` locates the response's `content`); `None` when `r` has no `content`.
fn media(r: &Value, at: &[&str]) -> Option<Media<String>> {
    let content = r.get("content")?.as_object()?;
    let list = (content.iter())
        .filter(|(_, m)| m.get("schema").is_some())
        .map(|(key, _)| {
            let tokens = at.iter().copied().chain([key.as_str(), "schema"]);
            (key.to_ascii_lowercase(), pointer(tokens))
        })
        .collect();
    Some(list)
}

/// A JSON pointer of `tokens`, percent-encoded for a URL fragment.
fn pointer<'a>(tokens: impl Iterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for t in tokens {
        out.push('/');
        for c in t.chars() {
            match c {
                '~' => out.push_str("~0"),
                '/' => out.push_str("~1"),
                '%' => out.push_str("%25"),
                ' ' => out.push_str("%20"),
                '"' => out.push_str("%22"),
                '<' => out.push_str("%3C"),
                '>' => out.push_str("%3E"),
                '`' => out.push_str("%60"),
                '#' => out.push_str("%23"),
                c => out.push(c),
            }
        }
    }
    out
}

/// Path part of a server URL (absolute or relative).
fn server_path(url: &str) -> &str {
    let path = match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |i| &rest[i..]),
        None => url,
    };
    path.split(['?', '#']).next().unwrap_or("")
}

fn segments(path: &str) -> Vec<String> {
    (path.split('/').filter(|s| !s.is_empty()))
        .map(str::to_owned)
        .collect()
}

/// Rewrites every `nullable: true` schema with a single `type` to `type: [T, "null"]`.
fn nullable(v: &mut Value) {
    match v {
        Value::Object(map) => {
            rewrite_nullable(map);
            map.values_mut().for_each(nullable);
        }
        Value::Array(items) => items.iter_mut().for_each(nullable),
        _ => {}
    }
}

fn rewrite_nullable(map: &mut Map<String, Value>) {
    if map.get("nullable") != Some(&Value::Bool(true)) {
        return;
    }
    if let Some(Value::String(t)) = map.get("type") {
        let t = Value::String(t.clone());
        map.insert("type".into(), Value::Array(vec![t, "null".into()]));
    }
}

impl Spec {
    /// The schema answering `ex`: the operation of its method whose template matches
    /// its path (the most literal segments first), the response of its status (exact,
    /// then `NXX`, then `default`), then the media type of its `Content-Type` (or a
    /// fallback). `None` when that response declares no `content`.
    pub(super) fn select(&self, ex: &Exchange) -> Result<Option<SchemaIndex>, Diagnostic> {
        let no_operation = || {
            Diagnostic::new(
                "assert.no_operation",
                format!(
                    "no operation of the spec answers {} {} with {}",
                    ex.method, ex.path, ex.status
                ),
            )
            .arg("method", ex.method.as_str())
            .arg("path", ex.path.as_str())
            .arg("status", ex.status.to_string())
        };
        let mut path = segments(&ex.path);
        if path.starts_with(&self.base) {
            path.drain(..self.base.len());
        }
        let (_, op) = (self.operations.iter().enumerate())
            .filter(|(_, o)| {
                o.method.eq_ignore_ascii_case(&ex.method) && matches(&o.segments, &path)
            })
            .max_by_key(|(i, o)| {
                let literal = o.segments.iter().filter(|s| !is_param(s)).count();
                // Ties go to the first declared operation.
                (literal, std::cmp::Reverse(*i))
            })
            .ok_or_else(no_operation)?;
        let status = ex.status.to_string();
        let range = format!("{}XX", status.chars().next().unwrap_or('0'));
        let content = [status.as_str(), range.as_str(), "default"]
            .iter()
            .find_map(|key| (op.responses.iter()).find(|(s, _)| s.eq_ignore_ascii_case(key)))
            .ok_or_else(no_operation)?;
        let Some(content) = &content.1 else {
            return Ok(None);
        };
        let own = (ex.content_type.as_deref())
            .and_then(|c| c.split(';').next())
            .map(|c| c.trim().to_ascii_lowercase());
        let found = (own.iter().map(String::as_str))
            .chain(MEDIA_FALLBACKS)
            .find_map(|key| content.iter().find(|(m, _)| m == key))
            .ok_or_else(no_operation)?;
        Ok(Some(found.1))
    }
}

fn is_param(segment: &str) -> bool {
    segment.starts_with('{') && segment.ends_with('}')
}

fn matches(template: &[String], path: &[String]) -> bool {
    template.len() == path.len() && (template.iter().zip(path)).all(|(t, p)| is_param(t) || t == p)
}
