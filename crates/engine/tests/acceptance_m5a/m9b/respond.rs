//! AC-06–AC-09: responses of a running mock (response/media/body choice, saved example
//! replay, `Prefer`, injected errors, CORS and preflight) over HTTP; the values only the
//! pure table exposes (`MockReply.headers`, `delay_ms`, a given `draw`) through
//! `sendrook_spec::mock::MockTable`.

use std::time::Instant;

use sendrook_model::{MockHitSource, MockKnobs};
use sendrook_spec::mock::{MockExample, MockRequest, MockTable};
use serde_json::json;

use super::support::*;

/// Small operations for the response-choice rows.
const RESP_SPEC: &str = "openapi: 3.1.0
info:
  title: Responses
  version: 1.0.0
paths:
  /media:
    get:
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: plain
            application/json:
              example: {a: 1}
  /def:
    get:
      responses:
        default:
          description: Any
          content:
            text/plain:
              example: d
  /two-x:
    get:
      responses:
        2XX:
          description: Any 2xx
          content:
            text/plain:
              example: two
  /both:
    get:
      responses:
        '201':
          description: Created
          content:
            text/plain:
              example: one
        2XX:
          description: Any 2xx
          content:
            text/plain:
              example: two
  /bad:
    get:
      responses:
        '400':
          description: Bad
          content:
            text/plain:
              example: bad
  /four:
    get:
      responses:
        4XX:
          description: Any 4xx
          content:
            text/plain:
              example: four
";

const RESP: &str = "specs/responses.yaml";

async fn resp(knobs: MockKnobs) -> (Fx, u16) {
    let fx = fx(&[(RESP, RESP_SPEC)]).await;
    let info = fx.start(def(spec(RESP), knobs)).await;
    (fx, info.port)
}

fn example(name: &str) -> MockHitSource {
    MockHitSource::Example { name: name.into() }
}

fn post(port: u16, prefer: &[&str]) -> impl std::future::Future<Output = Reply> {
    let headers: Vec<(String, String)> = prefer
        .iter()
        .map(|p| ("Prefer".to_string(), p.to_string()))
        .collect();
    async move {
        let h: Vec<(&str, &str)> = headers
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        http(port, "POST", "/v1/users", &h, None).await
    }
}

// ---------------------------------------------------------------- AC-06

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_list_users_spec_example_json() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get(info.port, "/v1/users").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.body, br#"[{"id":1,"name":"Ada"}]"#);
    let hit = &fx.hits(info.id, 1).await[0];
    assert_eq!(hit.source, MockHitSource::SpecExample);
    assert_eq!(hit.operation.as_deref(), Some("GET /users"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_create_user_first_named_example() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = post(info.port, &[]).await;
    assert_eq!(r.status, 201);
    assert_eq!(r.body, br#"{"id":7,"name":"Ada"}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_get_user_generated_from_schema() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get_h(info.port, "/v1/users/42", &[("X-Tenant", "a")]).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, br#"{"id":0,"name":"string"}"#);
    assert_eq!(
        fx.hits(info.id, 1).await[0].source,
        MockHitSource::Generated
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_users_me_text_plain() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get(info.port, "/v1/users/me").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("text/plain"));
    assert_eq!(r.body, b"me");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_delete_is_204_without_body_or_content_type() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = http(info.port, "DELETE", "/v1/users/42", &[], None).await;
    assert_eq!(r.status, 204);
    assert!(r.body.is_empty());
    assert_eq!(r.header("content-type"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_unmatched_accept_falls_back_to_json_and_default_sends_200() {
    let (_fx, port) = resp(MockKnobs::default()).await;
    let r = get_h(port, "/media", &[("Accept", "application/xml")]).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.json(), json!({"a": 1}));
    let d = get(port, "/def").await;
    assert_eq!(d.status, 200);
    assert_eq!(d.text(), "d");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_g_route_example_replays_status_headers_body() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let r = get(info.port, "/v1/users?page=1").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.body, br#"[{"id":1,"name":"Page One"}]"#);
    get_h(info.port, "/v1/health", &[("X-Probe", "on")]).await;
    let hits = e.fx.hits(info.id, 2).await;
    assert_eq!(hits[0].source, example("page 1"));
    assert_eq!(hits[0].operation.as_deref(), Some("GET /users"));
    assert_eq!(hits[1].source, example("up"));
    assert_eq!(hits[1].operation, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_h_range_keys_and_no_2xx_response() {
    let (fx, port) = resp(MockKnobs::default()).await;
    let two = get(port, "/two-x").await;
    assert_eq!((two.status, two.text().as_str()), (200, "two"));
    let both = get(port, "/both").await;
    assert_eq!((both.status, both.text().as_str()), (201, "one"));
    let bad = get(port, "/bad").await;
    assert_eq!(bad.status, 404);
    assert_eq!(bad.json()["code"], "mock.no_response");
    let id = fx.mocks.mock_list(&fx.engine)[0].id;
    assert_eq!(fx.hits(id, 3).await[2].source, MockHitSource::NoResponse);
    let (_fx2, injected) = resp(knobs(0, 100.0)).await;
    let r = get(injected, "/bad").await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["code"], "mock.no_response");
}

#[test]
fn ac06_i_framing_headers_of_a_saved_example_are_dropped() {
    let headers = [
        ("Content-Length", "999"),
        ("transfer-encoding", "chunked"),
        ("Connection", "close"),
        ("Keep-Alive", "timeout=5"),
        ("Content-Encoding", "gzip"),
        ("Date", "Mon, 01 Jan 2024 00:00:00 GMT"),
        ("Content-Type", "text/plain"),
        ("X-Custom", "1"),
    ];
    let ex = MockExample {
        name: "h".into(),
        method: "GET".into(),
        template: "/h".into(),
        query: vec![],
        headers: vec![],
        operation: None,
        status: 200,
        response_headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        body: b"hi".to_vec(),
    };
    let table = MockTable::build(None, vec![ex]);
    let reply = table.respond(&req("GET", "/h", &[]), &MockKnobs::default(), 0.5);
    assert_eq!(
        reply.headers,
        vec![
            ("Content-Type".to_string(), "text/plain".to_string()),
            ("X-Custom".to_string(), "1".to_string())
        ]
    );
    assert_eq!(reply.body, b"hi");
}

// ---------------------------------------------------------------- AC-07

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_prefer_code_picks_the_response_or_404() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = post(info.port, &["code=400"]).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.body, br#"{"code":"bad"}"#);
    let teapot = post(info.port, &["code=418"]).await;
    assert_eq!(teapot.status, 404);
    assert_eq!(teapot.json()["code"], "mock.no_response");
    assert_eq!(
        fx.hits(info.id, 2).await[1].source,
        MockHitSource::NoResponse
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_prefer_example_by_name_quoted_or_not() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    for prefer in ["example=bob", r#"code=201, example="bob""#] {
        let r = post(info.port, &[prefer]).await;
        assert_eq!(r.status, 201, "{prefer}");
        assert_eq!(r.body, br#"{"id":8,"name":"Bob"}"#, "{prefer}");
    }
    let hits = fx.hits(info.id, 2).await;
    assert!(hits.iter().all(|h| h.source == MockHitSource::SpecExample));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_prefer_unknown_example_is_404() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = post(info.port, &["example=nope"]).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["code"], "mock.no_response");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_prefer_dynamic_generates_from_schema_else_example() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get_h(info.port, "/v1/users", &[("Prefer", "dynamic=true")]).await;
    assert_eq!(r.body, br#"[{"id":0}]"#);
    let p = post(info.port, &["dynamic=true"]).await;
    assert_eq!(p.body, br#"{"id":7,"name":"Ada"}"#);
    assert_eq!(
        fx.hits(info.id, 1).await[0].source,
        MockHitSource::Generated
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_unknown_token_is_ignored_and_headers_merge() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = post(info.port, &["respond-async"]).await;
    assert_eq!(r.status, 201);
    assert_eq!(r.body, br#"{"id":7,"name":"Ada"}"#);
    let two = post(info.port, &["code=400", "respond-async"]).await;
    assert_eq!(two.status, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_prefer_example_picks_a_saved_example() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let r = get_h(info.port, "/v1/users", &[("Prefer", r#"example="page 1""#)]).await;
    assert_eq!(r.body, br#"[{"id":1,"name":"Page One"}]"#);
    assert_eq!(e.fx.hits(info.id, 1).await[0].source, example("page 1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_prefer_table_rows() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let port = info.port;
    // AC-07.h: header `PREFER`, value `Code=400` → 400 (names case-insensitive).
    let upper = http(port, "POST", "/v1/users", &[("PREFER", "Code=400")], None).await;
    assert_eq!(upper.status, 400);
    assert_eq!(post(port, &["code=400; x=1"]).await.status, 400);
    assert_eq!(post(port, &["code=abc"]).await.status, 201);
    assert_eq!(post(port, &["code=4000"]).await.status, 201);
    assert_eq!(post(port, &["code=400, code=201"]).await.status, 400);
    let both = post(port, &["example=bob, dynamic=true"]).await;
    assert_eq!(both.body, br#"{"id":8,"name":"Bob"}"#);

    let (_fx, rport) = resp(MockKnobs::default()).await;
    let four = get_h(rport, "/four", &[("Prefer", "code=404")]).await;
    assert_eq!((four.status, four.text().as_str()), (404, "four"));
    let def503 = get_h(rport, "/def", &[("Prefer", "code=503")]).await;
    assert_eq!(def503.status, 503);

    let e = scenario_e().await;
    let e_info = e.fx.start_users(MockKnobs::default()).await;
    let r = post(e_info.port, &[r#"code=400, example="201 Created""#]).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["code"], "mock.no_response");
}

// ---------------------------------------------------------------- AC-08

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_error_rate_100_injects_a_500_problem() {
    let fx = users().await;
    let info = fx.start_users(knobs(0, 100.0)).await;
    let r = get(info.port, "/v1/users").await;
    assert_eq!(r.status, 500);
    assert_eq!(r.header("content-type"), Some("application/problem+json"));
    assert_eq!(
        r.json(),
        json!({"type":"about:blank","title":"Injected error","status":500,"code":"mock.injected_error"})
    );
    let hit = &fx.hits(info.id, 1).await[0];
    assert_eq!(hit.source, MockHitSource::Injected);
    assert_eq!(hit.operation.as_deref(), Some("GET /users"));
}

fn users_table(examples: Vec<MockExample>) -> MockTable {
    let (doc, _) = sendrook_spec::parse(MOCK_USERS).unwrap();
    MockTable::build(Some(&doc), examples)
}

fn req(method: &str, path: &str, headers: &[(&str, &str)]) -> MockRequest {
    MockRequest {
        method: method.into(),
        path: path.into(),
        query: vec![],
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

#[test]
fn ac08_b_draw_against_error_rate() {
    let table = users_table(vec![]);
    let list = req("GET", "/v1/users", &[]);
    assert_eq!(table.respond(&list, &knobs(0, 5.0), 0.04).status, 500);
    assert_eq!(table.respond(&list, &knobs(0, 5.0), 0.05).status, 200);
    assert_eq!(table.respond(&list, &knobs(0, 0.0), 0.0).status, 200);
    assert_eq!(table.respond(&list, &knobs(0, 100.0), 0.999).status, 500);
}

#[test]
fn ac08_c_delay_is_the_latency_for_every_matched_reply() {
    let saved = MockExample {
        name: "saved".into(),
        method: "GET".into(),
        template: "/saved".into(),
        query: vec![],
        headers: vec![],
        operation: None,
        status: 200,
        response_headers: vec![],
        body: b"s".to_vec(),
    };
    let table = users_table(vec![saved]);
    let k = knobs(250, 0.0);
    let normal = table.respond(&req("GET", "/v1/users", &[]), &k, 0.5);
    assert_eq!((normal.status, normal.delay_ms), (200, 250));
    let ex = table.respond(&req("GET", "/saved", &[]), &k, 0.5);
    assert_eq!((ex.status, ex.delay_ms), (200, 250));
    let none = table.respond(
        &req("POST", "/v1/users", &[("Prefer", "code=418")]),
        &k,
        0.5,
    );
    assert_eq!((none.status, none.delay_ms), (404, 250));
    let injected = table.respond(&req("GET", "/v1/users", &[]), &knobs(250, 100.0), 0.0);
    assert_eq!((injected.status, injected.delay_ms), (500, 250));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_404_405_and_no_response_are_never_injected() {
    let fx = users().await;
    let info = fx.start_users(knobs(0, 100.0)).await;
    assert_eq!(get(info.port, "/v1/nope").await.status, 404);
    assert_eq!(
        http(info.port, "PUT", "/v1/users/42", &[], None)
            .await
            .status,
        405
    );
    assert_eq!(post(info.port, &["code=418"]).await.status, 404);
}

// ---------------------------------------------------------------- AC-09

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_every_reply_carries_cors_headers() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    for path in ["/v1/users", "/v1/nope"] {
        let r = get(info.port, path).await;
        assert_eq!(r.header("access-control-allow-origin"), Some("*"), "{path}");
        assert_eq!(
            r.header("access-control-expose-headers"),
            Some("*"),
            "{path}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_preflight_is_204_with_cors_grants() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = http(
        info.port,
        "OPTIONS",
        "/v1/users",
        &[
            ("Access-Control-Request-Method", "POST"),
            ("Access-Control-Request-Headers", "x-tenant"),
        ],
        None,
    )
    .await;
    assert_eq!(r.status, 204);
    assert_eq!(
        r.header("access-control-allow-methods"),
        Some("GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS")
    );
    assert_eq!(r.header("access-control-allow-headers"), Some("x-tenant"));
    assert_eq!(r.header("access-control-max-age"), Some("600"));
    let bare = http(
        info.port,
        "OPTIONS",
        "/v1/users",
        &[("Access-Control-Request-Method", "POST")],
        None,
    )
    .await;
    assert_eq!(bare.header("access-control-allow-headers"), Some("*"));
    assert_eq!(
        fx.hits(info.id, 1).await[0].source,
        MockHitSource::Preflight
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_preflight_skips_latency_and_injection_plain_options_is_405() {
    let fx = users().await;
    let info = fx.start_users(knobs(2000, 100.0)).await;
    let t = Instant::now();
    let r = http(
        info.port,
        "OPTIONS",
        "/v1/users",
        &[("Access-Control-Request-Method", "POST")],
        None,
    )
    .await;
    assert!(t.elapsed().as_millis() < 1000, "{:?}", t.elapsed());
    assert_eq!(r.status, 204);
    let plain = http(info.port, "OPTIONS", "/v1/users", &[], None).await;
    assert_eq!(plain.status, 405);
    assert_eq!(plain.header("allow"), Some("GET, POST"));
}
