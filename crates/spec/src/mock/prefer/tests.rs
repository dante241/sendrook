//! Contract: `parse_prefer(&[&str]) -> Prefer {code, example, dynamic}` and the `Prefer`
//! branch of `respond::matched`, reached through `MockTable::respond`: table "› Thuần ›
//! Chọn response" (row `code=NNN`: key `NNN` → `NXX`/`Nxx` → `default` → 404
//! `NO_RESPONSE`, status sent always NNN) and table "› `Prefer`"; plus
//! `sendrook_import::openapi::Resolver::{examples, generate}` ("› Import").

use sendrook_import::openapi::{Resolver, decode};
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Value, json};

use crate::fixture::MOCK_USERS;
use crate::mock::prefer::{Prefer, parse_prefer};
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

/// `method path` with one `Prefer` header per entry of `prefer`.
fn preferring(method: &str, path: &str, prefer: &[&str]) -> MockRequest {
    let headers: Vec<(&str, &str)> = prefer.iter().map(|v| ("Prefer", *v)).collect();
    req(method, path, &[], &headers)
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

fn knobs(error_rate: f64) -> MockKnobs {
    MockKnobs {
        latency_ms: 0,
        error_rate,
    }
}

fn none() -> MockKnobs {
    knobs(0.0)
}

/// Status, body and source of `reply`.
fn outcome(reply: MockReply) -> (u16, Vec<u8>, MockHitSource) {
    (reply.status, reply.body, reply.source)
}

fn body_json(reply: &MockReply) -> Value {
    serde_json::from_slice(&reply.body).unwrap()
}

/// `reply` is the 404 `NO_RESPONSE` problem.
fn assert_no_response(reply: &MockReply) {
    assert_eq!(reply.status, 404);
    assert_eq!(body_json(reply)["code"], NO_RESPONSE);
    assert_eq!(reply.source, MockHitSource::NoResponse);
}

fn saved(
    name: &str,
    method: &str,
    template: &str,
    query: &[(&str, &str)],
    operation: &str,
    status: u16,
    body: &[u8],
) -> MockExample {
    MockExample {
        name: name.into(),
        method: method.into(),
        template: template.into(),
        query: pairs(query),
        headers: vec![],
        operation: Some(operation.into()),
        status,
        response_headers: pairs(&[("Content-Type", "application/json")]),
        body: body.to_vec(),
    }
}

/// Saved examples of scenario E linked to an operation: `page 1` (GET `/users`, query
/// `page=1`, 200, `[{"id":1,"name":"Page One"}]`) and `201 Created` (POST `/users`, 201,
/// `{"id":9,"name":"Saved"}`).
fn scenario_e() -> Vec<MockExample> {
    vec![
        saved(
            "page 1",
            "GET",
            "/users",
            &[("page", "1")],
            "GET /users",
            200,
            br#"[{"id":1,"name":"Page One"}]"#,
        ),
        saved(
            "201 Created",
            "POST",
            "/users",
            &[],
            "POST /users",
            201,
            br#"{"id":9,"name":"Saved"}"#,
        ),
    ]
}

// Contract: `parse_prefer(&[&str]) -> Prefer {code, example, dynamic}`; every `Prefer`
// value joined in order, split on `,`, `;…` dropped, names case-insensitive, quotes
// optional, first of a name wins, `code` kept only with exactly 3 digits.
#[test]
fn parse_prefer_follows_the_table() {
    let prefer = parse_prefer(&[
        "Code=400; x=1, EXAMPLE=\"page 1\"",
        "dynamic=true, code=201",
    ]);
    assert_eq!(prefer.code.as_deref(), Some("400"));
    assert_eq!(prefer.example.as_deref(), Some("page 1"));
    assert!(prefer.dynamic);
    assert_eq!(parse_prefer(&["code=abc"]).code, None);
    assert_eq!(parse_prefer(&["code=4000"]).code, None);
    assert_eq!(
        parse_prefer(&["example=bob"]).example.as_deref(),
        Some("bob")
    );
    for values in [&["respond-async"][..], &[][..]] {
        let Prefer {
            code,
            example,
            dynamic,
        } = parse_prefer(values);
        assert_eq!((code, example, dynamic), (None, None, false), "{values:?}");
    }
}

// AC-07.a: `Prefer: code=400` → 400 `{"code":"bad"}`; `Prefer: code=418` → 404
// `mock.no_response`, source `NoResponse`.
#[test]
fn ac07_a_code_picks_the_response() {
    let table = users(vec![]);
    let reply = table.respond(
        &preferring("POST", "/v1/users", &["code=400"]),
        &none(),
        0.0,
    );
    assert_eq!(reply.status, 400);
    assert_eq!(reply.body, br#"{"code":"bad"}"#);
    assert_eq!(reply.source, MockHitSource::SpecExample);

    let reply = table.respond(
        &preferring("POST", "/v1/users", &["code=418"]),
        &none(),
        0.0,
    );
    assert_no_response(&reply);
}

// AC-07.b: `Prefer: example=bob` and `Prefer: code=201, example="bob"` → 201
// `{"id":8,"name":"Bob"}`, source `SpecExample`.
#[test]
fn ac07_b_spec_example_by_name() {
    let table = users(vec![]);
    for prefer in ["example=bob", "code=201, example=\"bob\""] {
        let reply = table.respond(&preferring("POST", "/v1/users", &[prefer]), &none(), 0.0);
        assert_eq!(reply.status, 201, "{prefer}");
        assert_eq!(reply.body, br#"{"id":8,"name":"Bob"}"#, "{prefer}");
        assert_eq!(reply.source, MockHitSource::SpecExample, "{prefer}");
    }
}

// AC-07.c: `Prefer: example=nope` → 404 `mock.no_response`.
#[test]
fn ac07_c_unknown_example_is_no_response() {
    let table = users(vec![]);
    let reply = table.respond(
        &preferring("POST", "/v1/users", &["example=nope"]),
        &none(),
        0.0,
    );
    assert_no_response(&reply);
}

// AC-07.d: `GET /v1/users` + `Prefer: dynamic=true` → `[{"id":0}]`, source `Generated`;
// `POST /v1/users` + `dynamic=true` (no schema) → example `{"id":7,"name":"Ada"}`.
#[test]
fn ac07_d_dynamic_generates_from_the_schema() {
    let table = users(vec![]);
    let reply = table.respond(
        &preferring("GET", "/v1/users", &["dynamic=true"]),
        &none(),
        0.0,
    );
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, br#"[{"id":0}]"#);
    assert_eq!(reply.source, MockHitSource::Generated);

    let reply = table.respond(
        &preferring("POST", "/v1/users", &["dynamic=true"]),
        &none(),
        0.0,
    );
    assert_eq!(reply.status, 201);
    assert_eq!(reply.body, br#"{"id":7,"name":"Ada"}"#);
    assert_eq!(reply.source, MockHitSource::SpecExample);
}

// AC-07.e: `Prefer: respond-async` → as without `Prefer`; two `Prefer` headers
// (`code=400` and `respond-async`) → 400.
#[test]
fn ac07_e_unknown_tokens_are_ignored() {
    let table = users(vec![]);
    let plain = table.respond(&req("POST", "/v1/users", &[], &[]), &none(), 0.0);
    let async_ = table.respond(
        &preferring("POST", "/v1/users", &["respond-async"]),
        &none(),
        0.0,
    );
    assert_eq!(async_.status, 201);
    assert_eq!(outcome(async_), outcome(plain));

    let two = preferring("POST", "/v1/users", &["code=400", "respond-async"]);
    let reply = table.respond(&two, &none(), 0.0);
    assert_eq!(reply.status, 400);
    assert_eq!(reply.body, br#"{"code":"bad"}"#);
}

// AC-07.f: scenario E `GET /v1/users` + `Prefer: example="page 1"` → saved example
// `page 1` (`[{"id":1,"name":"Page One"}]`), source `Example`.
#[test]
fn ac07_f_saved_example_by_name() {
    let table = users(scenario_e());
    let reply = table.respond(
        &preferring("GET", "/v1/users", &["example=\"page 1\""]),
        &none(),
        0.0,
    );
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, br#"[{"id":1,"name":"Page One"}]"#);
    assert_eq!(
        reply.source,
        MockHitSource::Example {
            name: "page 1".into()
        }
    );
}

// AC-07.g: `Resolver::examples(media of 201 createUser)` → `[("ada", {"id":7,"name":"Ada"}),
// ("bob", {"id":8,"name":"Bob"})]`; an example `$ref` to `components/examples` is resolved;
// a media without `examples` → `[]`.
#[test]
fn ac07_g_resolver_examples_in_declaration_order() {
    let doc = decode(MOCK_USERS.as_bytes()).unwrap();
    let created =
        &doc["paths"]["/users"]["post"]["responses"]["201"]["content"]["application/json"];
    assert_eq!(
        Resolver::new(&doc).examples(created),
        vec![
            ("ada".to_owned(), json!({"id": 7, "name": "Ada"})),
            ("bob".to_owned(), json!({"id": 8, "name": "Bob"})),
        ]
    );
    let bad = &doc["paths"]["/users"]["post"]["responses"]["400"]["content"]["application/json"];
    assert_eq!(Resolver::new(&doc).examples(bad), vec![]);

    let referenced = json!({
        "openapi": "3.1.0",
        "info": {"title": "Refs", "version": "1"},
        "paths": {},
        "components": {"examples": {"carl": {"value": {"id": 3}}}},
        "x-media": {"examples": {
            "first": {"value": 1},
            "carl": {"$ref": "#/components/examples/carl"},
        }},
    });
    assert_eq!(
        Resolver::new(&referenced).examples(&referenced["x-media"]),
        vec![
            ("first".to_owned(), json!(1)),
            ("carl".to_owned(), json!({"id": 3})),
        ]
    );
}

// AC-07.h: table `Prefer`: `PREFER`-value `Code=400` → 400; `code=400; x=1` → 400;
// `code=abc` and `code=4000` → as without `Prefer`; `code=400, code=201` → 400 (first
// wins); `example=bob, dynamic=true` → `{"id":8,"name":"Bob"}` (example wins over
// dynamic); `responses {'4XX': …}` + `code=404` → status 404; `responses {default: …}` +
// `code=503` → status 503; scenario E `POST /v1/users` + `code=400, example="201 Created"`
// → 404 `mock.no_response`.
#[test]
fn ac07_h_prefer_table() {
    let table = users(vec![]);
    let post = |headers: &[(&str, &str)]| {
        table.respond(&req("POST", "/v1/users", &[], headers), &none(), 0.0)
    };
    let plain = outcome(post(&[]));
    assert_eq!(post(&[("PREFER", "Code=400")]).status, 400);
    assert_eq!(post(&[("Prefer", "code=400; x=1")]).status, 400);
    assert_eq!(outcome(post(&[("Prefer", "code=abc")])), plain);
    assert_eq!(outcome(post(&[("Prefer", "code=4000")])), plain);
    assert_eq!(post(&[("Prefer", "code=400, code=201")]).status, 400);
    let reply = post(&[("Prefer", "example=bob, dynamic=true")]);
    assert_eq!(reply.body, br#"{"id":8,"name":"Bob"}"#);
    assert_eq!(reply.source, MockHitSource::SpecExample);

    let class = things(json!({"4XX": {"description": "Client error"}}));
    let reply = class.respond(&preferring("GET", "/things", &["code=404"]), &none(), 0.0);
    assert_eq!(reply.status, 404);
    let default = things(json!({"default": {"description": "Any"}}));
    let reply = default.respond(&preferring("GET", "/things", &["code=503"]), &none(), 0.0);
    assert_eq!(reply.status, 503);

    // "nhận khi không `code` hoặc `code` = status của nó": 201 ≠ 400, and response 400
    // has no spec example of that name.
    let e = users(scenario_e());
    let reply = e.respond(
        &preferring("POST", "/v1/users", &["code=400, example=\"201 Created\""]),
        &none(),
        0.0,
    );
    assert_no_response(&reply);
    let reply = e.respond(
        &preferring("POST", "/v1/users", &["code=201, example=\"201 Created\""]),
        &none(),
        0.0,
    );
    assert_eq!(reply.status, 201);
    assert_eq!(reply.body, br#"{"id":9,"name":"Saved"}"#);
    assert_eq!(
        reply.source,
        MockHitSource::Example {
            name: "201 Created".into()
        }
    );
}

// AC-07.i: `Resolver::generate(schema of 200 listUsers)` → `[{"id":0}]` although the
// media has an `example`; the importer's `example` keeps the media example.
#[test]
fn ac07_i_resolver_generate_ignores_the_media_example() {
    let doc = decode(MOCK_USERS.as_bytes()).unwrap();
    let media = &doc["paths"]["/users"]["get"]["responses"]["200"]["content"]["application/json"];
    assert_eq!(
        Resolver::new(&doc).generate(&media["schema"]),
        json!([{"id": 0}])
    );
    assert_eq!(
        Resolver::new(&doc).example(media),
        Some(json!([{"id": 1, "name": "Ada"}]))
    );
}

// AC-08.d: `Prefer: code=418` + `error_rate 100` → 404, never 500; "sau `Prefer`: tiêm
// lỗi (`draw * 100 < error_rate` → 500)" for a response `Prefer` picked.
#[test]
fn ac08_d_injection_after_prefer() {
    let table = users(vec![]);
    let all = knobs(100.0);
    let reply = table.respond(&preferring("POST", "/v1/users", &["code=418"]), &all, 0.0);
    assert_no_response(&reply);

    let reply = table.respond(&preferring("POST", "/v1/users", &["code=400"]), &all, 0.0);
    assert_eq!(reply.status, 500);
    assert_eq!(body_json(&reply)["code"], INJECTED_ERROR);
    assert_eq!(reply.source, MockHitSource::Injected);
}
