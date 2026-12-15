//! Contract: `MockTable::{build(Option<&Value>, Vec<MockExample>) -> MockTable,
//! operations() -> u32, examples() -> u32, route(&MockRequest) -> RouteMatch<'_>,
//! respond(&MockRequest, &MockKnobs, f64) -> MockReply}`; `RouteMatch::{Operation {key, op,
//! path_item}, Example {name, example}, MethodNotAllowed {allow}, NoRoute {detail}}`; tests
//! follow `key`, `name`, `allow`, `detail`.

use sendrook_import::openapi::decode;
use sendrook_model::{MockHitSource, MockKnobs};
use serde_json::{Value, json};

use super::*;
use crate::fixture::MOCK_USERS;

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

fn spec(text: &str) -> Value {
    decode(text.as_bytes()).unwrap()
}

fn users(examples: Vec<MockExample>) -> MockTable {
    MockTable::build(Some(&spec(MOCK_USERS)), examples)
}

fn example(
    name: &str,
    method: &str,
    template: &str,
    query: &[(&str, &str)],
    headers: &[(&str, &str)],
) -> MockExample {
    MockExample {
        name: name.into(),
        method: method.into(),
        template: template.into(),
        query: pairs(query),
        headers: pairs(headers),
        operation: None,
        status: 200,
        response_headers: vec![],
        body: vec![],
    }
}

/// Saved examples of scenario E: `page 1` {GET, `/users`, query `[("page","1")]`, operation
/// `Some("GET /users")`}, `201 Created` {POST, `/users`, operation `Some("POST /users")`},
/// `up` {GET, `/health`, headers `[("X-Probe","on")]`, operation None}.
fn scenario_e() -> Vec<MockExample> {
    let mut page = example("page 1", "GET", "/users", &[("page", "1")], &[]);
    page.operation = Some("GET /users".into());
    let mut created = example("201 Created", "POST", "/users", &[], &[]);
    created.operation = Some("POST /users".into());
    created.status = 201;
    let up = example("up", "GET", "/health", &[], &[("X-Probe", "on")]);
    vec![page, created, up]
}

fn key(m: RouteMatch<'_>) -> String {
    match m {
        RouteMatch::Operation { key, .. } => key,
        other => panic!("expected an operation, got {other:?}"),
    }
}

fn name(m: RouteMatch<'_>) -> String {
    match m {
        RouteMatch::Example { name, .. } => name.to_owned(),
        other => panic!("expected an example, got {other:?}"),
    }
}

fn no_route(m: RouteMatch<'_>) -> String {
    match m {
        RouteMatch::NoRoute { detail } => detail,
        other => panic!("expected no route, got {other:?}"),
    }
}

fn header<'a>(reply: &'a MockReply, name: &str) -> Option<&'a str> {
    (reply.headers.iter())
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn body(reply: &MockReply) -> Value {
    serde_json::from_slice(&reply.body).unwrap()
}

fn knobs() -> MockKnobs {
    MockKnobs {
        latency_ms: 250,
        error_rate: 0.0,
    }
}

// AC-03.a: `GET /v1/users` and `GET /users` → `RouteMatch::Operation` `"GET /users"`;
// `get /v1/users` (lowercase method) matches too.
#[test]
fn ac03_a_operation_matches_with_and_without_base_and_any_method_case() {
    let table = users(vec![]);
    assert_eq!(key(table.route(&get("/v1/users"))), "GET /users");
    assert_eq!(key(table.route(&get("/users"))), "GET /users");
    assert_eq!(
        key(table.route(&req("get", "/v1/users", &[], &[]))),
        "GET /users"
    );
}

// AC-03.b: `GET /v1/users/me` → `"GET /users/me"` (more literals than `/users/{id}`),
// `X-Tenant` not required.
#[test]
fn ac03_b_most_literal_template_wins() {
    let table = users(vec![]);
    assert_eq!(key(table.route(&get("/v1/users/me"))), "GET /users/me");
    // With `x-tenant` both `/users/me` and `/users/{id}` match; only literal count decides.
    let tenant = req("GET", "/v1/users/me", &[], &[("x-tenant", "a")]);
    assert_eq!(key(table.route(&tenant)), "GET /users/me");
}

// AC-03.c: `GET /v1/users/42` + `x-tenant: a` → `"GET /users/{id}"`; without the header the
// operation does not match.
#[test]
fn ac03_c_required_header_is_matched_case_insensitively() {
    let table = users(vec![]);
    let with = req("GET", "/v1/users/42", &[], &[("x-tenant", "a")]);
    assert_eq!(key(table.route(&with)), "GET /users/{id}");
    assert!(matches!(
        table.route(&get("/v1/users/42")),
        RouteMatch::NoRoute { .. }
    ));
}

// AC-03.d: two templates with the same literal count matching the same path → the operation
// declared first wins.
#[test]
fn ac03_d_tie_goes_to_the_operation_declared_first() {
    let doc = spec(
        "openapi: 3.1.0
info:
  title: Tie
  version: 1.0.0
paths:
  /{kind}/b:
    get:
      responses:
        '200':
          description: OK
  /a/{id}:
    get:
      responses:
        '200':
          description: OK
",
    );
    let table = MockTable::build(Some(&doc), vec![]);
    assert_eq!(key(table.route(&get("/a/b"))), "GET /{kind}/b");
}

// AC-03.e: an operation with a `required: true` query parameter matches only when the query
// has that name.
#[test]
fn ac03_e_required_query_parameter_must_be_present() {
    let doc = spec(
        "openapi: 3.1.0
info:
  title: Search
  version: 1.0.0
paths:
  /search:
    get:
      parameters:
        - name: q
          in: query
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
",
    );
    let table = MockTable::build(Some(&doc), vec![]);
    let with = req("GET", "/search", &[("q", "x")], &[]);
    assert_eq!(key(table.route(&with)), "GET /search");
    assert!(matches!(
        table.route(&get("/search")),
        RouteMatch::NoRoute { .. }
    ));
}

// AC-03.f: `table.operations() == 5`, `table.examples() == 0` for `MOCK_USERS`.
#[test]
fn ac03_f_counts_operations_and_examples() {
    let table = users(vec![]);
    assert_eq!(table.operations(), 5);
    assert_eq!(table.examples(), 0);
}

// AC-04.a: `GET /v1/nope` → `NoRoute`; `respond` → 404, `Content-Type:
// application/problem+json`, body exactly `{"type":"about:blank","title":"No
// route","status":404,"code":"mock.no_route","detail":"GET /v1/nope"}`, source `NoRoute`,
// `operation None`; knobs `latency_ms 250` → `delay_ms == 250`.
#[test]
fn ac04_a_unknown_path_is_a_404_problem() {
    let table = users(vec![]);
    assert!(matches!(
        table.route(&get("/v1/nope")),
        RouteMatch::NoRoute { .. }
    ));
    let reply = table.respond(&get("/v1/nope"), &knobs(), 0.5);
    assert_eq!(reply.status, 404);
    assert_eq!(
        header(&reply, "content-type"),
        Some("application/problem+json")
    );
    assert_eq!(
        body(&reply),
        json!({"type":"about:blank","title":"No route","status":404,"code":"mock.no_route","detail":"GET /v1/nope"})
    );
    assert_eq!(reply.source, MockHitSource::NoRoute);
    assert_eq!(reply.operation, None);
    assert_eq!(reply.delay_ms, 250);
}

// AC-04.b: `PUT /v1/users/42` → 405, `Allow: DELETE, GET`, body `code
// "mock.method_not_allowed"`, source `MethodNotAllowed`; knobs `latency_ms 250` →
// `delay_ms == 250`.
#[test]
fn ac04_b_known_path_with_other_method_is_a_405_with_allow() {
    let table = users(vec![]);
    let put = req("PUT", "/v1/users/42", &[], &[]);
    match table.route(&put) {
        RouteMatch::MethodNotAllowed { allow } => assert_eq!(allow, ["DELETE", "GET"]),
        other => panic!("expected method not allowed, got {other:?}"),
    }
    let reply = table.respond(&put, &knobs(), 0.5);
    assert_eq!(reply.status, 405);
    assert_eq!(header(&reply, "allow"), Some("DELETE, GET"));
    assert_eq!(
        header(&reply, "content-type"),
        Some("application/problem+json")
    );
    assert_eq!(body(&reply)["code"], "mock.method_not_allowed");
    assert_eq!(reply.source, MockHitSource::MethodNotAllowed);
    assert_eq!(reply.delay_ms, 250);
}

// AC-04: `Allow` = methods of the routes matching the path (operation and route example;
// example constraints not considered here), uppercase, sorted, joined `", "`.
#[test]
fn ac04_b_allow_counts_example_methods_ignoring_their_constraints() {
    let patch = example("patch", "patch", "/users/{id}", &[], &[("X-Mode", "on")]);
    let table = users(vec![patch]);
    let reply = table.respond(&req("PUT", "/v1/users/42", &[], &[]), &knobs(), 0.5);
    assert_eq!(reply.status, 405);
    assert_eq!(header(&reply, "allow"), Some("DELETE, GET, PATCH"));
}

// Contract: `doc() -> Option<&Value>` (spec root kept as a copy); `examples_for(key)` = saved
// examples with `operation == Some(key)`, in list order, constraints ignored.
#[test]
fn doc_and_examples_for_expose_the_spec_and_linked_examples() {
    let doc = spec(MOCK_USERS);
    let mut second = example("page 2", "GET", "/users", &[("page", "2")], &[]);
    second.operation = Some("GET /users".into());
    let mut examples = scenario_e();
    examples.push(second);
    let table = MockTable::build(Some(&doc), examples);
    assert_eq!(table.doc(), Some(&doc));
    let names: Vec<&str> = (table.examples_for("GET /users"))
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, ["page 1", "page 2"]);
    assert_eq!(table.examples_for("DELETE /users/{id}").count(), 0);
    assert_eq!(MockTable::build(None, vec![]).doc(), None);
}

// AC-04.c: `GET /v1/users/42` without `X-Tenant` → 404 `mock.no_route`, `detail` contains
// `X-Tenant`.
#[test]
fn ac04_c_missing_required_header_is_named_in_the_404() {
    let table = users(vec![]);
    let reply = table.respond(&get("/v1/users/42"), &knobs(), 0.5);
    assert_eq!(reply.status, 404);
    let body = body(&reply);
    assert_eq!(body["code"], "mock.no_route");
    assert!(
        body["detail"].as_str().unwrap().contains("X-Tenant"),
        "{body}"
    );
}

// AC-04.d: `MockTable::build(None, vec![])` → every request `NoRoute`.
// AC-04: empty table (`build(None, [])`) → every request 404 `mock.no_route`.
#[test]
fn ac04_d_empty_table_routes_nothing() {
    let table = MockTable::build(None, vec![]);
    for r in [
        get("/v1/users"),
        get("/users"),
        req("POST", "/users", &[], &[]),
        get("/"),
    ] {
        assert!(
            matches!(table.route(&r), RouteMatch::NoRoute { .. }),
            "{r:?}"
        );
        let reply = table.respond(&r, &knobs(), 0.5);
        assert_eq!(reply.status, 404);
        assert_eq!(body(&reply)["code"], "mock.no_route");
    }
}

// AC-05.a: scenario E `GET /v1/users?page=1` → `RouteMatch::Example` `page 1`;
// `GET /v1/users?page=2` and `GET /v1/users` → `Operation "GET /users"`.
#[test]
fn ac05_a_example_constraints_decide_over_the_operation() {
    let table = users(scenario_e());
    let page1 = req("GET", "/v1/users", &[("page", "1")], &[]);
    assert_eq!(name(table.route(&page1)), "page 1");
    let page2 = req("GET", "/v1/users", &[("page", "2")], &[]);
    assert_eq!(key(table.route(&page2)), "GET /users");
    assert_eq!(key(table.route(&get("/v1/users"))), "GET /users");
}

// AC-05.b: `POST /v1/users` → example `201 Created` (example beats operation).
#[test]
fn ac05_b_saved_example_beats_the_operation() {
    let table = users(scenario_e());
    let post = req("POST", "/v1/users", &[], &[]);
    assert_eq!(name(table.route(&post)), "201 Created");
}

// AC-05.c: `GET /v1/health` + `x-probe: on` → example `up`; without header → `NoRoute`;
// `POST /v1/health` → `MethodNotAllowed {allow: ["GET"]}` (example template counts as a
// matching path).
#[test]
fn ac05_c_example_only_route_with_header_constraint() {
    let table = users(scenario_e());
    let probe = req("GET", "/v1/health", &[], &[("x-probe", "on")]);
    assert_eq!(name(table.route(&probe)), "up");
    // AC-04: `detail` of a 404 = `"<METHOD> <path>"` + the missing parameter/constraint names.
    let detail = no_route(table.route(&get("/v1/health")));
    assert!(detail.starts_with("GET /v1/health"), "{detail}");
    assert!(detail.contains("X-Probe"), "{detail}");
    match table.route(&req("POST", "/v1/health", &[], &[])) {
        RouteMatch::MethodNotAllowed { allow } => assert_eq!(allow, ["GET"]),
        other => panic!("expected method not allowed, got {other:?}"),
    }
}

// AC-05.d: two examples of the same route, one with an extra satisfied constraint → that one
// wins; equal score → the example listed first.
#[test]
fn ac05_d_more_constraints_win_then_list_order() {
    let table = MockTable::build(
        None,
        vec![
            example("plain", "GET", "/items", &[], &[]),
            example("filtered", "GET", "/items", &[("kind", "a")], &[]),
            example("plain again", "GET", "/items", &[], &[]),
        ],
    );
    let filtered = req("GET", "/items", &[("kind", "a")], &[]);
    assert_eq!(name(table.route(&filtered)), "filtered");
    assert_eq!(name(table.route(&get("/items"))), "plain");
}

// AC-05.e: `table.examples() == 3`; `build(None, examples)` → `GET /health` + matching header
// → `up`, `GET /users/42` → `NoRoute`.
#[test]
fn ac05_e_examples_alone_build_a_table() {
    assert_eq!(users(scenario_e()).examples(), 3);
    let table = MockTable::build(None, scenario_e());
    assert_eq!(table.examples(), 3);
    let probe = req("GET", "/health", &[], &[("X-Probe", "on")]);
    assert_eq!(name(table.route(&probe)), "up");
    no_route(table.route(&get("/users/42")));
}

// AC-05 / D22: literal query and header values of an example compare percent-decoded;
// `+` is a space only in the request's query string. The path stays literal.
#[test]
fn ac05_f_literal_values_compare_percent_decoded() {
    let table = MockTable::build(
        None,
        vec![
            example("ada", "GET", "/people", &[("name", "Ada Lovelace")], &[]),
            example("plus", "GET", "/sums", &[("q", "1+1")], &[]),
            example("hdr", "GET", "/hdr", &[], &[("x-who", "a b")]),
            example("raw path", "GET", "/a b", &[], &[]),
        ],
    );
    for sent in [
        "Ada%20Lovelace",
        "Ada+Lovelace",
        "Ada Lovelace",
        "Ada%20Lovelac%65",
    ] {
        let people = req("GET", "/people", &[("name", sent)], &[]);
        assert_eq!(name(table.route(&people)), "ada", "{sent}");
    }
    no_route(table.route(&req("GET", "/people", &[("name", "Ada%2BLovelace")], &[])));
    let sums = req("GET", "/sums", &[("q", "1%2B1")], &[]);
    assert_eq!(name(table.route(&sums)), "plus");
    no_route(table.route(&req("GET", "/sums", &[("q", "1+1")], &[])));
    let hdr = req("GET", "/hdr", &[], &[("X-Who", "a%20b")]);
    assert_eq!(name(table.route(&hdr)), "hdr");
    no_route(table.route(&req("GET", "/hdr", &[], &[("x-who", "a+b")])));
    no_route(table.route(&get("/a%20b")));
}
