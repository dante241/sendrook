//! The routing table of a mock: spec operations and saved examples.

use std::collections::BTreeSet;

use sendrook_import::openapi::{Resolver, operation_key, operations, resolve};
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Value, json};

use super::route::{decoded, literal_count, matches, segments, server_path};
use super::{METHOD_NOT_ALLOWED, MockExample, MockReply, MockRequest, NO_ROUTE, respond};

/// What a request matched.
#[derive(Debug)]
pub enum RouteMatch<'a> {
    /// A spec operation; `op` and `path_item` point into [`MockTable::doc`].
    Operation {
        key: String,
        op: &'a Value,
        path_item: &'a Value,
    },
    Example {
        name: &'a str,
        example: &'a MockExample,
    },
    MethodNotAllowed {
        allow: Vec<String>,
    },
    NoRoute {
        detail: String,
    },
}

/// Routes of a spec and saved examples.
#[derive(Debug)]
pub struct MockTable {
    doc: Option<Value>,
    /// Segments of the path of `servers[0].url`.
    base: Vec<String>,
    operations: Vec<Operation>,
    examples: Vec<MockExample>,
    /// Template segments of each of `examples`.
    example_segments: Vec<Vec<String>>,
}

/// A spec operation, in declaration order.
#[derive(Debug)]
struct Operation {
    key: String,
    /// Lowercase, as in the spec.
    method: &'static str,
    path: String,
    segments: Vec<String>,
    /// Names of the `required` query parameters.
    query: Vec<String>,
    /// Names of the `required` header parameters.
    headers: Vec<String>,
}

impl MockTable {
    pub fn build(spec: Option<&Value>, examples: Vec<MockExample>) -> MockTable {
        let doc = spec.cloned();
        let mut ops = vec![];
        let mut base = vec![];
        if let Some(doc) = &doc {
            let url = doc.pointer("/servers/0/url").and_then(Value::as_str);
            base = url.map(|u| segments(server_path(u))).unwrap_or_default();
            let mut resolver = Resolver::new(doc);
            for o in operations(doc) {
                let Some(item) = path_item(doc, &o.path) else {
                    continue;
                };
                let (mut query, mut headers) = (vec![], vec![]);
                for p in resolver.parameters(item, o.op) {
                    if p.get("required") != Some(&Value::Bool(true)) {
                        continue;
                    }
                    let name = p.get("name").and_then(Value::as_str).unwrap_or_default();
                    match p.get("in").and_then(Value::as_str) {
                        Some("query") => query.push(name.to_owned()),
                        Some("header") => headers.push(name.to_owned()),
                        _ => {}
                    }
                }
                ops.push(Operation {
                    key: operation_key(o.method, &o.path),
                    method: o.method,
                    segments: segments(&o.path),
                    path: o.path,
                    query,
                    headers,
                });
            }
        }
        let example_segments = examples.iter().map(|e| segments(&e.template)).collect();
        MockTable {
            doc,
            base,
            operations: ops,
            examples,
            example_segments,
        }
    }

    /// Operations of the spec.
    pub fn operations(&self) -> u32 {
        u32::try_from(self.operations.len()).unwrap_or(u32::MAX)
    }

    /// Saved examples.
    pub fn examples(&self) -> u32 {
        u32::try_from(self.examples.len()).unwrap_or(u32::MAX)
    }

    /// The spec root.
    pub fn doc(&self) -> Option<&Value> {
        self.doc.as_ref()
    }

    /// Saved examples of operation `key`, in list order, constraints ignored.
    pub fn examples_for<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a MockExample> + 'a {
        self.examples
            .iter()
            .filter(move |e| e.operation.as_deref() == Some(key))
    }

    /// Saved examples first, then spec operations. Within each, the best score wins
    /// (examples: literal segments then constraints; operations: literal segments), ties
    /// go to the earlier one. A path that fits only other methods is `MethodNotAllowed`.
    pub fn route(&self, req: &MockRequest) -> RouteMatch<'_> {
        let path = segments(&req.path);
        let stripped = (!self.base.is_empty() && path.starts_with(&self.base))
            .then(|| &path[self.base.len()..]);
        let fits = |t: &[String]| matches(t, &path) || stripped.is_some_and(|s| matches(t, s));
        let method = req.method.to_ascii_uppercase();
        let mut allow = BTreeSet::new();
        let mut missing: Vec<&str> = vec![];

        let mut best: Option<((usize, usize), &MockExample)> = None;
        for (e, t) in self.examples.iter().zip(&self.example_segments) {
            if !fits(t) {
                continue;
            }
            allow.insert(e.method.to_ascii_uppercase());
            if !e.method.eq_ignore_ascii_case(&method) {
                continue;
            }
            // Literal values compare percent-decoded; `+` is a space only in the
            // request's query string, as a saved value is already a plain value.
            let absent = (e.query.iter())
                .filter(|(k, v)| {
                    !(req.query.iter()).any(|(n, w)| {
                        decoded(n, true) == decoded(k, false)
                            && decoded(w, true) == decoded(v, false)
                    })
                })
                .chain(e.headers.iter().filter(|(k, v)| {
                    !(req.headers.iter()).any(|(n, w)| {
                        n.eq_ignore_ascii_case(k) && decoded(w, false) == decoded(v, false)
                    })
                }))
                .map(|(k, _)| k.as_str());
            let before = missing.len();
            missing.extend(absent);
            if missing.len() > before {
                continue;
            }
            let score = (literal_count(t), e.query.len() + e.headers.len());
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, e));
            }
        }
        if let Some((_, example)) = best {
            return RouteMatch::Example {
                name: &example.name,
                example,
            };
        }

        let mut best: Option<(usize, &Operation)> = None;
        for o in self.operations.iter().filter(|o| fits(&o.segments)) {
            allow.insert(o.method.to_ascii_uppercase());
            if !o.method.eq_ignore_ascii_case(&method) {
                continue;
            }
            let absent = (o.query.iter())
                .filter(|q| !req.query.iter().any(|(n, _)| n == *q))
                .chain(
                    o.headers
                        .iter()
                        .filter(|h| !req.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(h))),
                )
                .map(String::as_str);
            let before = missing.len();
            missing.extend(absent);
            if missing.len() > before {
                continue;
            }
            let score = literal_count(&o.segments);
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, o));
            }
        }
        if let Some((_, o)) = best
            && let Some(doc) = &self.doc
            && let Some(path_item) = path_item(doc, &o.path)
            && let Some(op) = path_item.get(o.method)
        {
            return RouteMatch::Operation {
                key: o.key.clone(),
                op,
                path_item,
            };
        }

        if !allow.is_empty() && !allow.contains(&method) {
            return RouteMatch::MethodNotAllowed {
                allow: allow.into_iter().collect(),
            };
        }
        let mut detail = format!("{method} {}", req.path);
        if !missing.is_empty() {
            let mut seen = BTreeSet::new();
            missing.retain(|m| seen.insert(*m));
            detail.push_str(" (missing ");
            detail.push_str(&missing.join(", "));
            detail.push(')');
        }
        RouteMatch::NoRoute { detail }
    }

    pub fn respond(&self, req: &MockRequest, knobs: &MockKnobs, draw: f64) -> MockReply {
        match self.route(req) {
            RouteMatch::NoRoute { detail } => {
                let body = problem(404, "No route", NO_ROUTE, Some(&detail));
                reply(404, vec![], body, MockHitSource::NoRoute, knobs)
            }
            RouteMatch::MethodNotAllowed { allow } => {
                let body = problem(405, "Method not allowed", METHOD_NOT_ALLOWED, None);
                let allow = ("allow".to_owned(), allow.join(", "));
                reply(
                    405,
                    vec![allow],
                    body,
                    MockHitSource::MethodNotAllowed,
                    knobs,
                )
            }
            matched => respond::matched(self, &matched, req, knobs, draw),
        }
    }
}

/// The path item of `path` in `doc`, its `$ref` followed.
fn path_item<'a>(doc: &'a Value, path: &str) -> Option<&'a Value> {
    let item = doc.get("paths")?.get(path)?;
    match item.get("$ref").and_then(Value::as_str) {
        Some(reference) => resolve(doc, reference).ok(),
        None => Some(item),
    }
}

/// A problem body (RFC 9457).
fn problem(status: u16, title: &str, code: &str, detail: Option<&str>) -> Value {
    let mut body = json!({"type": "about:blank", "title": title, "status": status, "code": code});
    if let Some(detail) = detail {
        body["detail"] = detail.into();
    }
    body
}

/// A problem reply delayed by the latency knob.
fn reply(
    status: u16,
    headers: Vec<(String, String)>,
    body: Value,
    source: MockHitSource,
    knobs: &MockKnobs,
) -> MockReply {
    let content_type = (
        "content-type".to_owned(),
        "application/problem+json".to_owned(),
    );
    MockReply {
        status,
        headers: [vec![content_type], headers].concat(),
        body: body.to_string().into_bytes(),
        source,
        operation: None,
        delay_ms: knobs.latency_ms,
    }
}

#[cfg(test)]
mod tests;
