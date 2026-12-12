//! No-code assertions of a request, checked against its response after the send.

pub(crate) mod schema;

use sendrook_model::{Assertion, Response, TestResult};

/// Test results of the enabled `rows` against `response`, whose body starts with `head`.
#[expect(dead_code, reason = "called from send once rows are evaluated")]
pub(crate) fn evaluate(
    rows: &[Assertion],
    response: &Response,
    head: &[u8],
    owner: &str,
) -> Vec<TestResult> {
    let _ = (rows, response, head, owner);
    Vec::new()
}
