//! The reply to a request that matched a route.

use sendrook_import::openapi::{Resolver, resolve};
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Map, Value, json};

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
    let mut reply = match route {
        RouteMatch::Operation { key, op, .. } => {
            let Some(doc) = table.doc() else {
                unreachable!("an operation route comes from a spec")
            };
            operation(doc, key, op, req)
        }
        RouteMatch::Example { name, example } => replay(name, example),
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

/// The response of `op` chosen by status key, then media type, with its example body.
fn operation(doc: &Value, key: &str, op: &Value, req: &MockRequest) -> MockReply {
    let Some((status, response)) = op
        .get("responses")
        .and_then(Value::as_object)
        .and_then(|responses| select(doc, responses))
    else {
        return problem(
            404,
            "No response",
            NO_RESPONSE,
            MockHitSource::NoResponse,
            Some(key.to_owned()),
        );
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
        return reply;
    };
    reply
        .headers
        .push(("content-type".to_owned(), media_type.to_owned()));
    let Some(value) = Resolver::new(doc).example(media) else {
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
    let json = media_type.eq_ignore_ascii_case("application/json") || media_type.ends_with("+json");
    reply.body = match value {
        Value::String(text) if !json => text.into_bytes(),
        value => value.to_string().into_bytes(),
    };
    reply
}

/// The status sent and the response object: the lowest numeric 2xx key, then `2XX`/`2xx`
/// (200), then `default` (200).
fn select<'a>(doc: &'a Value, responses: &'a Map<String, Value>) -> Option<(u16, &'a Value)> {
    let numeric = responses
        .iter()
        .filter(|(k, _)| k.len() == 3 && k.starts_with('2'))
        .filter_map(|(k, v)| Some((k.parse::<u16>().ok()?, v)))
        .min_by_key(|(status, _)| *status);
    let (status, response) = numeric.or_else(|| {
        let other = ["2XX", "2xx", "default"]
            .iter()
            .find_map(|k| responses.get(*k))?;
        Some((200, other))
    })?;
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
