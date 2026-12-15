//! The reply to a request that matched a route.

use sendrook_import::openapi::{Resolver, operation_key, operations, resolve};
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Map, Value, json};

use super::prefer::{Prefer, parse_prefer};
use super::route::MEDIA_FALLBACKS;
use super::{
    INJECTED_ERROR, MockExample, MockReply, MockRequest, MockTable, NO_RESPONSE, RouteMatch,
};

/// Headers of a saved example that describe its original framing, not its content.
const FRAMING: [&str; 6] = [
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "content-encoding",
    "date",
];

/// The reply to `req`, which matched `route` of `table`.
pub fn matched(
    table: &MockTable,
    route: &RouteMatch<'_>,
    req: &MockRequest,
    knobs: &MockKnobs,
    draw: f64,
) -> MockReply {
    let values: Vec<&str> = (req.headers.iter())
        .filter(|(k, _)| k.eq_ignore_ascii_case("prefer"))
        .map(|(_, v)| v.as_str())
        .collect();
    let prefer = parse_prefer(&values);
    let mut reply = match route {
        RouteMatch::Operation { key, op, .. } => {
            let Some(doc) = table.doc() else {
                unreachable!("an operation route comes from a spec")
            };
            preferred(table, doc, key, op, req, &prefer)
        }
        // A `Prefer` on a route example linked to an operation picks among that
        // operation's responses and examples instead.
        RouteMatch::Example { name, example } => {
            let linked = (prefer != Prefer::default())
                .then_some(example.operation.as_deref())
                .flatten()
                .zip(table.doc());
            let op = linked.and_then(|(key, doc)| {
                let found = operations(doc)
                    .into_iter()
                    .find(|o| operation_key(o.method, &o.path) == key)?;
                Some((doc, key, found.op))
            });
            match op {
                Some((doc, key, op)) => preferred(table, doc, key, op, req, &prefer),
                None => replay(name, example),
            }
        }
        RouteMatch::MethodNotAllowed { .. } | RouteMatch::NoRoute { .. } => {
            unreachable!("MockTable::respond answers unmatched routes itself")
        }
    };
    if reply.source != MockHitSource::NoResponse && draw * 100.0 < knobs.error_rate {
        reply = problem(
            500,
            "Injected error",
            INJECTED_ERROR,
            MockHitSource::Injected,
            reply.operation,
        );
    }
    reply.delay_ms = knobs.latency_ms;
    reply
}

/// The saved example of operation `key` that `prefer` names (when its status fits
/// `prefer`'s code), replayed; else the response of `op`.
fn preferred(
    table: &MockTable,
    doc: &Value,
    key: &str,
    op: &Value,
    req: &MockRequest,
    prefer: &Prefer,
) -> MockReply {
    let saved = prefer.example.as_deref().and_then(|name| {
        table.examples_for(key).find(|e| {
            e.name == name
                && (prefer.code.as_deref()).is_none_or(|code| code.parse() == Ok(e.status))
        })
    });
    match saved {
        Some(example) => replay(&example.name, example),
        None => operation(doc, key, op, req, prefer),
    }
}

/// The response of `op` chosen by status key, then media type, with its body: the spec
/// example `prefer` names, else one generated when `prefer` is dynamic and the media has a
/// schema, else the media's example.
fn operation(doc: &Value, key: &str, op: &Value, req: &MockRequest, prefer: &Prefer) -> MockReply {
    let no_response = || {
        problem(
            404,
            "No response",
            NO_RESPONSE,
            MockHitSource::NoResponse,
            Some(key.to_owned()),
        )
    };
    let Some((status, response)) = op
        .get("responses")
        .and_then(Value::as_object)
        .and_then(|responses| select(doc, responses, prefer.code.as_deref()))
    else {
        return no_response();
    };
    let mut reply = MockReply {
        status,
        headers: vec![],
        body: vec![],
        source: MockHitSource::SpecExample,
        operation: Some(key.to_owned()),
        delay_ms: 0,
    };
    let content = response.get("content").and_then(Value::as_object);
    let Some((media_type, media)) = content.and_then(|content| media(content, req)) else {
        return match prefer.example {
            Some(_) => no_response(),
            None => reply,
        };
    };
    reply
        .headers
        .push(("content-type".to_owned(), media_type.to_owned()));
    let mut resolver = Resolver::new(doc);
    let value = if let Some(name) = &prefer.example {
        let named = resolver
            .examples(media)
            .into_iter()
            .find(|(n, _)| n == name);
        let Some((_, value)) = named else {
            return no_response();
        };
        value
    } else if let Some(schema) = media.get("schema").filter(|_| prefer.dynamic) {
        reply.source = MockHitSource::Generated;
        resolver.generate(schema)
    } else {
        let Some(value) = resolver.example(media) else {
            return reply;
        };
        let from_spec = media.get("example").is_some()
            || media
                .get("examples")
                .and_then(Value::as_object)
                .is_some_and(|examples| !examples.is_empty());
        if !from_spec {
            reply.source = MockHitSource::Generated;
        }
        value
    };
    let json = media_type.eq_ignore_ascii_case("application/json") || media_type.ends_with("+json");
    reply.body = match value {
        Value::String(text) if !json => text.into_bytes(),
        value => value.to_string().into_bytes(),
    };
    reply
}

/// The status sent and the response object. Without `code`: the lowest numeric 2xx key,
/// then `2XX`/`2xx` (200), then `default` (200). With a 3-digit `code` NNN: key NNN, then
/// `NXX`/`Nxx`, then `default`, always sent as NNN.
fn select<'a>(
    doc: &'a Value,
    responses: &'a Map<String, Value>,
    code: Option<&str>,
) -> Option<(u16, &'a Value)> {
    let (status, response) = match code {
        Some(code) => {
            let class = &code[..1];
            let response = [
                code,
                &format!("{class}XX"),
                &format!("{class}xx"),
                "default",
            ]
            .iter()
            .find_map(|k| responses.get(*k))?;
            (code.parse().ok()?, response)
        }
        None => {
            let numeric = responses
                .iter()
                .filter(|(k, _)| k.len() == 3 && k.starts_with('2'))
                .filter_map(|(k, v)| Some((k.parse::<u16>().ok()?, v)))
                .min_by_key(|(status, _)| *status);
            numeric.or_else(|| {
                let other = ["2XX", "2xx", "default"]
                    .iter()
                    .find_map(|k| responses.get(*k))?;
                Some((200, other))
            })?
        }
    };
    match response.get("$ref").and_then(Value::as_str) {
        Some(reference) => Some((status, resolve(doc, reference).ok()?)),
        None => Some((status, response)),
    }
}

/// The first `content` key that `Accept` takes, else the first of `MEDIA_FALLBACKS`
/// present, else the first key.
fn media<'a>(content: &'a Map<String, Value>, req: &MockRequest) -> Option<(&'a str, &'a Value)> {
    let accept: Vec<&str> = req
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("accept"))
        .flat_map(|(_, v)| v.split(','))
        .map(|range| range.split(';').next().unwrap_or_default().trim())
        .filter(|range| !range.is_empty())
        .collect();
    let takes = |media_type: &str| {
        accept.iter().any(|range| match range.strip_suffix("/*") {
            Some("*") => true,
            Some(kind) => media_type
                .split_once('/')
                .is_some_and(|(t, _)| t.eq_ignore_ascii_case(kind)),
            None => range.eq_ignore_ascii_case(media_type),
        })
    };
    content
        .iter()
        .find(|(k, _)| takes(k))
        .or_else(|| {
            MEDIA_FALLBACKS
                .iter()
                .find_map(|f| content.get_key_value(*f))
        })
        .or_else(|| content.iter().next())
        .map(|(k, v)| (k.as_str(), v))
}

/// A saved example as recorded, without its framing headers.
fn replay(name: &str, example: &MockExample) -> MockReply {
    let headers = example
        .response_headers
        .iter()
        .filter(|(k, _)| !FRAMING.iter().any(|f| k.eq_ignore_ascii_case(f)))
        .cloned()
        .collect();
    MockReply {
        status: example.status,
        headers,
        body: example.body.clone(),
        source: MockHitSource::Example {
            name: name.to_owned(),
        },
        operation: example.operation.clone(),
        delay_ms: 0,
    }
}

/// A problem reply (RFC 9457).
fn problem(
    status: u16,
    title: &str,
    code: &str,
    source: MockHitSource,
    operation: Option<String>,
) -> MockReply {
    let body = json!({"type": "about:blank", "title": title, "status": status, "code": code});
    MockReply {
        status,
        headers: vec![("content-type".into(), "application/problem+json".into())],
        body: body.to_string().into_bytes(),
        source,
        operation,
        delay_ms: 0,
    }
}

#[cfg(test)]
mod tests;
