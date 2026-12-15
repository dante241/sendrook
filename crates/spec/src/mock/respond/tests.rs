//! Contract: `respond::matched(&MockTable, &RouteMatch, &MockRequest, &MockKnobs, f64) ->
//! MockReply`, reached through `MockTable::respond(&MockRequest, &MockKnobs, f64)`; the
//! response of an operation follows the table "› Thuần › Chọn response" (row without
//! `code`); a route example is replayed ("› Phát lại example đã lưu"); error injection
//! `draw * 100 < error_rate` → 500 `mock.injected_error`. The `Prefer` branch is not
//! covered here ("nhánh `Prefer` để lại cho T4b").

use sendrook_import::openapi::decode;
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Value, json};

use crate::fixture::MOCK_USERS;
use crate::mock::{INJECTED_ERROR, MockExample, MockReply, MockRequest, MockTable, NO_RESPONSE};

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn req(method: &str, path: &str, query: &[(&str, &str)], headers: &[(&str, &str)]) -> MockRequest {
    MockRequest {
        method: method.into(),
        path: path.into(),
        query: pairs(query),
        headers: pairs(headers),
    }
}

fn get(path: &str) -> MockRequest {
    req("GET", path, &[], &[])
}

fn users(examples: Vec<MockExample>) -> MockTable {
    let spec = decode(MOCK_USERS.as_bytes()).unwrap();
    MockTable::build(Some(&spec), examples)
}

/// A table of a small spec whose `/things` GET has `responses`.
fn things(responses: Value) -> MockTable {
    let spec = json!({
        "openapi": "3.1.0",
        "info": {"title": "Things", "version": "1"},
        "paths": {"/things": {"get": {"responses": responses}}},
    });
    MockTable::build(Some(&spec), vec![])
}

fn knobs(latency_ms: u32, error_rate: f64) -> MockKnobs {
    MockKnobs {
        latency_ms,
        error_rate,
    }
}

fn none() -> MockKnobs {
    knobs(0, 0.0)
}

/// The value of header `name` (case-insensitive), if any.
fn header<'a>(reply: &'a MockReply, name: &str) -> Option<&'a str> {
    reply
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn body_json(reply: &MockReply) -> Value {
    serde_json::from_slice(&reply.body).unwrap()
}

/// Saved examples of scenario E: `page 1` {GET `/users`, query `page=1`, operation
/// `Some("GET /users")`, 200, `Content-Type: application/json`,
/// `[{"id":1,"name":"Page One"}]`}, `up` {GET `/health`, header `X-Probe: on`, operation
/// None, 200, `Content-Type: text/plain`, `ok`}.
fn scenario_e() -> Vec<MockExample> {
    let page = MockExample {
        name: "page 1".into(),
        method: "GET".into(),
        template: "/users".into(),
        query: pairs(&[("page", "1")]),
        headers: vec![],
        operation: Some("GET /users".into()),
        status: 200,
        response_headers: pairs(&[("Content-Type", "application/json")]),
        body: br#"[{"id":1,"name":"Page One"}]"#.to_vec(),
    };
    let up = MockExample {
        name: "up".into(),
        method: "GET".into(),
        template: "/health".into(),
        query: vec![],
        headers: pairs(&[("X-Probe", "on")]),
        operation: None,
        status: 200,
        response_headers: pairs(&[("Content-Type", "text/plain")]),
        body: b"ok".to_vec(),
    };
    vec![page, up]
}

fn page1() -> MockRequest {
    req("GET", "/v1/users", &[("page", "1")], &[])
}

// AC-06.a: `GET /v1/users` → 200, `Content-Type: application/json`, body byte
// `[{"id":1,"name":"Ada"}]`, source `SpecExample`, operation `Some("GET /users")`.
#[test]
fn ac06_a_spec_example_of_the_lowest_2xx() {
    let reply = users(vec![]).respond(&get("/v1/users"), &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(header(&reply, "Content-Type"), Some("application/json"));
    assert_eq!(reply.body, br#"[{"id":1,"name":"Ada"}]"#);
    assert_eq!(reply.source, MockHitSource::SpecExample);
    assert_eq!(reply.operation.as_deref(), Some("GET /users"));
}

// AC-06.b: `POST /v1/users` → 201 `{"id":7,"name":"Ada"}` (first example of `examples`).
#[test]
fn ac06_b_first_of_examples() {
    let reply = users(vec![]).respond(&req("POST", "/v1/users", &[], &[]), &none(), 0.0);
    assert_eq!(reply.status, 201);
    assert_eq!(header(&reply, "Content-Type"), Some("application/json"));
    assert_eq!(reply.body, br#"{"id":7,"name":"Ada"}"#);
    assert_eq!(reply.source, MockHitSource::SpecExample);
    assert_eq!(reply.operation.as_deref(), Some("POST /users"));
}

// AC-06.c: `GET /v1/users/42` + `X-Tenant` → 200 `{"id":0,"name":"string"}`, source
// `Generated` (from the schema, deterministic).
#[test]
fn ac06_c_generated_from_the_schema() {
    let request = req("GET", "/v1/users/42", &[], &[("X-Tenant", "acme")]);
    let table = users(vec![]);
    let reply = table.respond(&request, &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(header(&reply, "Content-Type"), Some("application/json"));
    assert_eq!(reply.body, br#"{"id":0,"name":"string"}"#);
    assert_eq!(reply.source, MockHitSource::Generated);
    assert_eq!(reply.operation.as_deref(), Some("GET /users/{id}"));
    assert_eq!(table.respond(&request, &none(), 0.5).body, reply.body);
}

// AC-06.d: `GET /v1/users/me` → 200 `Content-Type: text/plain`, body byte `me` (non-JSON
// media + string example → the string's bytes).
#[test]
fn ac06_d_text_example_as_raw_bytes() {
    let reply = users(vec![]).respond(&get("/v1/users/me"), &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(header(&reply, "Content-Type"), Some("text/plain"));
    assert_eq!(reply.body, b"me");
    assert_eq!(reply.source, MockHitSource::SpecExample);
}

// AC-06.e: `DELETE /v1/users/42` → 204, empty body, no `Content-Type` header.
#[test]
fn ac06_e_no_content_no_content_type() {
    let reply = users(vec![]).respond(&req("DELETE", "/v1/users/42", &[], &[]), &none(), 0.0);
    assert_eq!(reply.status, 204);
    assert!(reply.body.is_empty());
    assert_eq!(header(&reply, "Content-Type"), None);
    assert_eq!(reply.operation.as_deref(), Some("DELETE /users/{id}"));
}

// AC-06.f: `Accept: application/xml` → media `application/json` (fallback order of
// `route::MEDIA_FALLBACKS`, not the first key); a response with only `default` → 200.
#[test]
fn ac06_f_accept_fallback_and_default() {
    let table = things(json!({
        "default": {
            "description": "Any",
            "content": {
                "text/plain": {"example": "plain"},
                "application/json": {"example": {"ok": true}},
            },
        },
    }));
    let request = req("GET", "/things", &[], &[("Accept", "application/xml")]);
    let reply = table.respond(&request, &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(header(&reply, "Content-Type"), Some("application/json"));
    assert_eq!(reply.body, br#"{"ok":true}"#);
}

/// `Content-Type` and body of `GET /things` with `headers`, whose 200 has `content`.
fn media_of(content: Value, headers: &[(&str, &str)]) -> (Option<String>, Vec<u8>) {
    let table = things(json!({"200": {"description": "OK", "content": content}}));
    let reply = table.respond(&req("GET", "/things", &[], headers), &none(), 0.0);
    assert_eq!(reply.status, 200);
    (
        header(&reply, "Content-Type").map(str::to_owned),
        reply.body,
    )
}

fn typed(media: &str, body: &[u8]) -> (Option<String>, Vec<u8>) {
    (Some(media.to_owned()), body.to_vec())
}

// AC-06: "media = khoá `content` đầu khớp `Accept` (`*/*`, `type/*` được hiểu)".
#[test]
fn ac06_accept_picks_the_first_matching_key() {
    let content = json!({
        "text/plain": {"example": "t"},
        "application/json": {"example": {"a": 1}},
        "image/png": {"example": "png"},
    });
    let accept = |value| media_of(content.clone(), &[("Accept", value)]);
    assert_eq!(
        accept("application/json"),
        typed("application/json", br#"{"a":1}"#)
    );
    assert_eq!(accept("image/*"), typed("image/png", b"png"));
    assert_eq!(accept("*/*"), typed("text/plain", b"t"));
    assert_eq!(
        accept("application/xml, image/png;q=0.5"),
        typed("image/png", b"png")
    );
    // No `Accept` → `route::MEDIA_FALLBACKS` (`application/json` first).
    assert_eq!(
        media_of(content.clone(), &[]),
        typed("application/json", br#"{"a":1}"#)
    );
}

// AC-06: fallbacks are literal keys (`application/*+json` as in `Spec::select`), "rồi khoá
// đầu"; "media JSON = `application/json` hoặc kết thúc `+json`".
#[test]
fn ac06_fallback_literal_keys_then_first_key() {
    let star_json = json!({
        "text/plain": {"example": "t"},
        "application/*+json": {"example": "s"},
    });
    // `+json` media is JSON: a string example is written as a JSON string.
    assert_eq!(
        media_of(star_json, &[]),
        typed("application/*+json", br#""s""#)
    );
    let vendor = json!({"application/vnd.api+json": {"example": "v"}});
    assert_eq!(
        media_of(vendor, &[]),
        typed("application/vnd.api+json", br#""v""#)
    );
    let any = json!({"text/csv": {"example": "c"}, "*/*": {"example": "any"}});
    assert_eq!(media_of(any, &[]), typed("*/*", b"any"));
    let first = json!({"text/csv": {"example": "a,b"}, "text/plain": {"example": "t"}});
    assert_eq!(media_of(first, &[]), typed("text/csv", b"a,b"));
}

// AC-06: "media không JSON + example không phải chuỗi → byte JSON compact"; no example and
// no schema → empty body, `Content-Type` = the chosen media.
#[test]
fn ac06_body_of_non_json_media_and_empty_media() {
    let object = json!({"text/plain": {"example": {"a": 1, "b": [true]}}});
    assert_eq!(
        media_of(object, &[]),
        typed("text/plain", br#"{"a":1,"b":[true]}"#)
    );
    let empty = json!({"application/json": {}});
    assert_eq!(media_of(empty, &[]), typed("application/json", b""));
}

// AC-06.g: route example `page 1` → status 200, header `Content-Type: application/json`,
// body byte of the example, source `Example {name: "page 1"}`, operation
// `Some("GET /users")`; example `up` → operation `None`.
#[test]
fn ac06_g_route_example_is_replayed() {
    let table = users(scenario_e());
    let reply = table.respond(&page1(), &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(header(&reply, "Content-Type"), Some("application/json"));
    assert_eq!(reply.body, br#"[{"id":1,"name":"Page One"}]"#);
    assert_eq!(
        reply.source,
        MockHitSource::Example {
            name: "page 1".into()
        }
    );
    assert_eq!(reply.operation.as_deref(), Some("GET /users"));

    let probe = req("GET", "/v1/health", &[], &[("X-Probe", "on")]);
    let reply = table.respond(&probe, &none(), 0.0);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, b"ok");
    assert_eq!(reply.source, MockHitSource::Example { name: "up".into() });
    assert_eq!(reply.operation, None);
}

// AC-06.h: only `2XX` → 200; `201` and `2XX` → 201; only `'400'` → 404 `mock.no_response`,
// source `NoResponse`, still 404 with `error_rate 100`.
#[test]
fn ac06_h_response_key_order_and_no_response() {
    let ok = json!({"description": "OK"});
    let range = things(json!({"2XX": ok}));
    assert_eq!(range.respond(&get("/things"), &none(), 0.0).status, 200);
    let lower = things(json!({"2xx": ok}));
    assert_eq!(lower.respond(&get("/things"), &none(), 0.0).status, 200);
    let both = things(json!({"2XX": ok, "201": ok}));
    assert_eq!(both.respond(&get("/things"), &none(), 0.0).status, 201);
    let lowest = things(json!({"202": ok, "default": ok, "201": ok}));
    assert_eq!(lowest.respond(&get("/things"), &none(), 0.0).status, 201);

    let bad = things(json!({"400": ok}));
    for knobs in [none(), knobs(0, 100.0)] {
        let reply = bad.respond(&get("/things"), &knobs, 0.999);
        assert_eq!(reply.status, 404);
        assert_eq!(
            header(&reply, "Content-Type"),
            Some("application/problem+json")
        );
        assert_eq!(body_json(&reply)["code"], NO_RESPONSE);
        assert_eq!(reply.source, MockHitSource::NoResponse);
    }
}

// AC-06.i: framing headers of a route example are dropped (case-insensitive), the others
// keep their order; body byte for byte.
#[test]
fn ac06_i_replay_drops_framing_headers() {
    let mut examples = scenario_e();
    examples[0].response_headers = pairs(&[
        ("Content-Length", "999"),
        ("transfer-encoding", "chunked"),
        ("Content-Type", "text/plain"),
        ("Connection", "close"),
        ("Keep-Alive", "timeout=5"),
        ("X-Custom", "1"),
        ("Content-Encoding", "gzip"),
        ("Date", "Mon, 14 Dec 2026 10:00:00 GMT"),
    ]);
    examples[0].body = b"raw \x00 bytes".to_vec();
    let reply = users(examples).respond(&page1(), &none(), 0.0);
    assert_eq!(
        reply.headers,
        pairs(&[("Content-Type", "text/plain"), ("X-Custom", "1")])
    );
    assert_eq!(reply.body, b"raw \x00 bytes");
}

// AC-08.a: `error_rate 100` + `draw 0.999` → 500, `Content-Type: application/problem+json`,
// body `{"type":"about:blank","title":"Injected error","status":500,"code":
// "mock.injected_error"}`, source `Injected`, operation kept (operation and route example).
#[test]
fn ac08_a_injected_error() {
    let table = users(scenario_e());
    let expected = json!({
        "type": "about:blank",
        "title": "Injected error",
        "status": 500,
        "code": INJECTED_ERROR,
    });
    for request in [get("/v1/users"), page1()] {
        let reply = table.respond(&request, &knobs(0, 100.0), 0.999);
        assert_eq!(reply.status, 500);
        assert_eq!(
            header(&reply, "Content-Type"),
            Some("application/problem+json")
        );
        assert_eq!(body_json(&reply), expected);
        assert_eq!(reply.source, MockHitSource::Injected);
        assert_eq!(reply.operation.as_deref(), Some("GET /users"));
    }
}

// AC-08.b: `error_rate 5`: `draw 0.04` → 500, `draw 0.05` → 200; `error_rate 0` +
// `draw 0.0` → 200.
#[test]
fn ac08_b_error_rate_threshold() {
    let table = users(vec![]);
    let users = get("/v1/users");
    assert_eq!(table.respond(&users, &knobs(0, 5.0), 0.04).status, 500);
    assert_eq!(table.respond(&users, &knobs(0, 5.0), 0.05).status, 200);
    assert_eq!(table.respond(&users, &knobs(0, 0.0), 0.0).status, 200);
}

// AC-08.c: `MockReply.delay_ms == latency_ms` for a normal reply, a route example,
// `no_response` and an injected 500.
#[test]
fn ac08_c_delay_is_the_latency() {
    let table = users(scenario_e());
    let slow = knobs(250, 0.0);
    assert_eq!(table.respond(&get("/v1/users"), &slow, 0.0).delay_ms, 250);
    assert_eq!(table.respond(&page1(), &slow, 0.0).delay_ms, 250);
    let injected = table.respond(&get("/v1/users"), &knobs(250, 100.0), 0.5);
    assert_eq!(injected.status, 500);
    assert_eq!(injected.delay_ms, 250);
    let bad = things(json!({"400": {"description": "Bad"}}));
    let reply = bad.respond(&get("/things"), &slow, 0.0);
    assert_eq!(reply.status, 404);
    assert_eq!(reply.delay_ms, 250);
}

// AC-08.d: `GET /v1/nope` / `PUT /v1/users/42` + `error_rate 100` → 404 / 405, never 500.
// (The `Prefer: code=418` case is the `Prefer` branch: "nhánh `Prefer` để lại cho T4b".)
#[test]
fn ac08_d_route_errors_are_never_injected() {
    let table = users(vec![]);
    let all = knobs(0, 100.0);
    assert_eq!(table.respond(&get("/v1/nope"), &all, 0.0).status, 404);
    let put = req("PUT", "/v1/users/42", &[], &[]);
    assert_eq!(table.respond(&put, &all, 0.0).status, 405);
}

// AC-06.h: `matched` with a route that has no reply (unmatched, or an operation of a table
// built without a spec) answers 404 `mock.no_response` and still applies the latency.
#[test]
fn ac06_h_unanswerable_route_is_no_response() {
    use crate::mock::RouteMatch;
    use crate::mock::respond::matched;

    let table = MockTable::build(None, vec![]);
    let op = json!({"responses": {"200": {"description": "OK"}}});
    let path_item = json!({"get": op});
    let routes = [
        RouteMatch::NoRoute {
            detail: "GET /x".into(),
        },
        RouteMatch::MethodNotAllowed {
            allow: vec!["GET".into()],
        },
        RouteMatch::Operation {
            key: "GET /x".into(),
            op: &op,
            path_item: &path_item,
        },
    ];
    for route in &routes {
        let reply = matched(&table, route, &get("/x"), &knobs(7, 0.0), 0.0);
        assert_eq!(reply.status, 404, "{route:?}");
        assert_eq!(body_json(&reply)["code"], NO_RESPONSE);
        assert_eq!(reply.source, MockHitSource::NoResponse);
        assert_eq!(reply.delay_ms, 7);
    }
}
