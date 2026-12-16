//! No-code assertions of a request, checked against its response after the send.

mod openapi;
pub(crate) mod schema;

use std::cmp::Ordering;
use std::time::Instant;

use regex::RegexBuilder;
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, Body, Diagnostic, Extra, KeyValue, Request,
    RequestSettings, Response, Scripts, TestResult, TestSource,
};
use serde_json::Value;
use serde_json_path::JsonPath;

use crate::console_redact::Secrets;
use crate::vars::Ancestry;

/// Compiled size cap of a `matches` pattern.
pub(crate) const REGEX_SIZE_LIMIT: usize = 1 << 20;

/// Header names of [`probe`] rows: `<prefix><row index>`.
const PROBE_PREFIX: &str = "x-sendrook-assertion-";

/// The rows the evaluation sees: enabled ones other than Schema / OpenAPI.
fn checked(rows: &[Assertion]) -> impl Iterator<Item = (usize, &Assertion)> {
    rows.iter().enumerate().filter(|(_, a)| {
        a.enabled
            && !matches!(
                a.target,
                AssertTarget::Schema { .. } | AssertTarget::OpenApi { .. }
            )
    })
}

/// Outcomes of the enabled Schema / OpenAPI rows of a request, in row order, with
/// their elapsed microseconds; `body` is the response body as JSON when it was parsed.
#[derive(Default)]
pub(crate) struct Files {
    pub outcomes: Vec<(Outcome, u64)>,
    pub body: Option<Result<Value, Diagnostic>>,
}

/// The headers of a [`probe`]: the Expected of each checked row of `rows`.
pub(crate) fn probe_headers(rows: &[Assertion]) -> impl Iterator<Item = KeyValue> + '_ {
    checked(rows).map(|(i, a)| KeyValue::new(format!("{PROBE_PREFIX}{i}"), a.expected.clone()))
}

/// A bare request (id and name of `of`) holding the Expected of each checked row of
/// `of` as a header value, so the send's own interpolation (scopes, secrets, data,
/// locals) resolves them.
pub(crate) fn probe(of: &Request) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: of.id,
        name: of.name.clone(),
        method: of.method.clone(),
        url: String::new(),
        params: vec![],
        path_params: vec![],
        headers: probe_headers(&of.assertions).collect(),
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::None,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Scripts::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

/// The Expected of row `index` in an interpolated [`probe`] (`None` when absent).
pub(crate) fn probed(probe: &Request, index: usize) -> Option<&str> {
    let name = format!("{PROBE_PREFIX}{index}");
    (probe.headers.iter())
        .find(|h| h.key == name)
        .map(|h| h.value.as_str())
}

/// Location of `request` as script tests name their owner: `<collection> / <folder…> /
/// <request>`.
pub(crate) fn owner(anc: &Ancestry, request: &str) -> String {
    let mut out = anc.collection.name.clone();
    for f in &anc.folders {
        out.push_str(" / ");
        out.push_str(&f.name);
    }
    out.push_str(" / ");
    out.push_str(request);
    out
}

/// Masks the known secrets of a test result: its name, error and reason.
pub(crate) fn mask_test(test: &mut TestResult, known: &Secrets) {
    known.scrub_in_place(&mut test.name);
    if let Some(e) = &mut test.error {
        known.scrub_in_place(e);
    }
    if let Some(r) = &mut test.reason {
        known.scrub_in_place(&mut r.message);
        for v in r.args.values_mut() {
            known.scrub_in_place(v);
        }
    }
}

/// Test results of the enabled `rows` against `response`; `expected(i)` is the
/// interpolated Expected of row `i`, `head` the body (`None` past the body limit),
/// `files` the outcomes of the Schema / OpenAPI rows.
pub(crate) fn evaluate(
    rows: &[Assertion],
    expected: impl Fn(usize) -> String,
    response: &Response,
    head: Option<&[u8]>,
    owner: &str,
    files: Files,
) -> Vec<TestResult> {
    let mut json = files.body;
    let mut file_outcomes = files.outcomes.into_iter();
    (rows.iter().enumerate())
        .filter(|(_, row)| row.enabled)
        .map(|(i, row)| {
            let start = Instant::now();
            let mut elapsed_us = None;
            let outcome = match &row.target {
                AssertTarget::Status => {
                    let status = response.status.to_string();
                    compare(
                        &Value::from(response.status),
                        &status,
                        &row.op,
                        &expected(i),
                    )
                }
                AssertTarget::Header { name } => {
                    match (response.headers.iter()).find(|(k, _)| k.eq_ignore_ascii_case(name)) {
                        Some((_, v)) => compare_text(v, &row.op, &expected(i)),
                        None => Err(Diagnostic::new(
                            "assert.header_missing",
                            format!("the response has no header {name}"),
                        )
                        .arg("name", name.as_str())),
                    }
                }
                AssertTarget::ResponseTime => {
                    let ms = response.timing.total as f64 / 1000.0;
                    let actual = Value::from(ms);
                    compare(&actual, &ms.to_string(), &row.op, &expected(i))
                }
                AssertTarget::JsonPath { path } => {
                    let body = json.get_or_insert_with(|| parse_body(head));
                    match body {
                        Ok(body) => select(body, path)
                            .and_then(|v| compare(&v, &text_of(&v), &row.op, &expected(i))),
                        Err(e) => Err(e.clone()),
                    }
                }
                AssertTarget::Schema { .. } | AssertTarget::OpenApi { .. } => {
                    let Some((outcome, us)) = file_outcomes.next() else {
                        unreachable!("one outcome per enabled file row")
                    };
                    elapsed_us = Some(us);
                    outcome
                }
            };
            TestResult {
                name: name(row),
                passed: outcome.is_ok(),
                error: outcome.as_ref().err().map(|d| d.message.clone()),
                source: TestSource::Assertion,
                owner: owner.to_owned(),
                elapsed_us: elapsed_us.unwrap_or_else(|| start.elapsed().as_micros() as u64),
                reason: outcome.err(),
            }
        })
        .collect()
}

/// The test name of `row`, as written.
fn name(row: &Assertion) -> String {
    let (op, expected) = (row.op.symbol(), &row.expected);
    match &row.target {
        AssertTarget::Status => format!("Status {op} {expected}"),
        AssertTarget::Header { name } => format!("Header {name} {op} {expected}"),
        AssertTarget::ResponseTime => format!("Response time {op} {expected} ms"),
        AssertTarget::JsonPath { path } => format!("{path} {op} {expected}"),
        AssertTarget::Schema { path } => format!("Schema {path} is valid"),
        AssertTarget::OpenApi { path } => format!("OpenAPI {path} is valid"),
    }
}

fn parse_body(head: Option<&[u8]>) -> Result<Value, Diagnostic> {
    let head = head.ok_or_else(|| {
        Diagnostic::new("assert.body_too_large", "the response body is over 8 MiB")
    })?;
    serde_json::from_slice(head)
        .map_err(|_| Diagnostic::new("assert.not_json", "the response body is not JSON"))
}

/// The value at `path`: one node as is, several as an array.
fn select(body: &Value, path: &str) -> Result<Value, Diagnostic> {
    let no_match =
        || Diagnostic::new("assert.no_match", format!("nothing matches {path}")).arg("path", path);
    let nodes = JsonPath::parse(path)
        .map_err(|_| no_match())?
        .query(body)
        .all();
    match nodes.as_slice() {
        [] => Err(no_match()),
        [one] => Ok((*one).clone()),
        many => Ok(Value::Array(many.iter().map(|v| (*v).clone()).collect())),
    }
}

/// `expected` as a JSON literal, or the text itself when it is not one.
fn json_literal(expected: &str) -> Value {
    serde_json::from_str(expected).unwrap_or_else(|_| Value::String(expected.to_owned()))
}

/// A string as is, any other value as JSON text.
fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `actual` (also as `actual_text`) against `expected` (text, read as a number when it
/// is one) with `op`.
fn compare(actual: &Value, actual_text: &str, op: &AssertOp, expected: &str) -> Outcome {
    compare_values(actual, actual_text, op, &json_literal(expected), expected)
}

/// A header value against `expected`: text for `==`, `!=`, `contains`, numbers for
/// `>`, `<`.
fn compare_text(actual: &str, op: &AssertOp, expected: &str) -> Outcome {
    let a = Value::String(actual.to_owned());
    let e = Value::String(expected.to_owned());
    match op {
        AssertOp::Gt | AssertOp::Lt => {
            let a = number(&json_literal(actual), actual)?;
            let e = number(&json_literal(expected), expected)?;
            check(order(a, e, op), actual, op, expected)
        }
        _ => compare_values(&a, actual, op, &e, expected),
    }
}

pub(crate) type Outcome = Result<(), Diagnostic>;

fn compare_values(
    actual: &Value,
    actual_text: &str,
    op: &AssertOp,
    expected: &Value,
    expected_text: &str,
) -> Outcome {
    let pass = match op {
        AssertOp::Eq => same(actual, expected),
        AssertOp::Ne => !same(actual, expected),
        AssertOp::Gt | AssertOp::Lt => {
            let a = number(actual, actual_text)?;
            let e = number(expected, expected_text)?;
            order(a, e, op)
        }
        AssertOp::Contains => match actual {
            Value::Array(items) => items.iter().any(|v| same(v, expected)),
            Value::Object(map) => map.contains_key(&text_of(expected)),
            _ => actual_text.contains(&text_of(expected)),
        },
        AssertOp::Matches => RegexBuilder::new(expected_text)
            .size_limit(REGEX_SIZE_LIMIT)
            .build()
            .map_err(|_| {
                Diagnostic::new(
                    "assert.invalid_regex",
                    format!("{expected_text} is not a valid regular expression"),
                )
                .arg("pattern", expected_text)
            })?
            .is_match(actual_text),
    };
    check(pass, actual_text, op, expected_text)
}

fn check(pass: bool, actual: &str, op: &AssertOp, expected: &str) -> Outcome {
    if pass {
        return Ok(());
    }
    let message = match op {
        AssertOp::Eq => format!("expected {expected}, got {actual}"),
        other => format!("expected {} {expected}, got {actual}", other.symbol()),
    };
    Err(Diagnostic::new("assert.mismatch", message)
        .arg("actual", actual)
        .arg("op", op.symbol())
        .arg("expected", expected))
}

/// Numbers compare as `f64`, anything else as JSON.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

fn number(v: &Value, text: &str) -> Result<f64, Diagnostic> {
    v.as_f64().ok_or_else(|| {
        Diagnostic::new("assert.not_a_number", format!("{text} is not a number")).arg("value", text)
    })
}

fn order(a: f64, e: f64, op: &AssertOp) -> bool {
    let want = match op {
        AssertOp::Gt => Ordering::Greater,
        _ => Ordering::Less,
    };
    a.partial_cmp(&e) == Some(want)
}
