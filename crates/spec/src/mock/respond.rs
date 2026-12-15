//! The reply to a request that matched a route.

use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::json;

use super::{MockReply, MockRequest, MockTable, NO_RESPONSE, RouteMatch};

/// The reply to `req`, which matched `route` of `table`.
pub fn matched(
    _table: &MockTable,
    _route: &RouteMatch<'_>,
    _req: &MockRequest,
    knobs: &MockKnobs,
    _draw: f64,
) -> MockReply {
    let body = json!({
        "type": "about:blank",
        "title": "No response",
        "status": 404,
        "code": NO_RESPONSE,
    });
    MockReply {
        status: 404,
        headers: vec![("content-type".into(), "application/problem+json".into())],
        body: body.to_string().into_bytes(),
        source: MockHitSource::NoResponse,
        operation: None,
        delay_ms: knobs.latency_ms,
    }
}

#[cfg(test)]
mod tests;
