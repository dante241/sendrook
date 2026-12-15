//! AC-03–AC-05: routing of a running mock (operation by method + template after the
//! base path, literal-count precedence, required query/header params, saved examples
//! with their constraints), observed over HTTP and in `mock_traffic`.

use std::time::Instant;

use sendrook_model::{MockHitSource, MockKnobs, MockSource, NewItem, ParentRef};

use super::support::*;

/// Two templates with one literal each, both matching `/a/b`.
const TIE_SPEC: &str = "openapi: 3.1.0
info:
  title: Tie
  version: 1.0.0
paths:
  /a/{x}:
    get:
      operationId: first
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: first
  /{y}/b:
    get:
      operationId: second
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: second
";

/// One operation with a required query parameter `q`.
const QUERY_SPEC: &str = "openapi: 3.1.0
info:
  title: Search
  version: 1.0.0
paths:
  /search:
    get:
      operationId: search
      parameters:
        - name: q
          in: query
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: found
";

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_get_users_with_and_without_base_and_lowercase_method() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    assert_eq!(get(info.port, "/users").await.status, 200);
    let lower = http(info.port, "get", "/v1/users", &[], None).await;
    assert_eq!(lower.status, 200);
    let hits = fx.hits(info.id, 3).await;
    for h in &hits {
        // AC-03.a: `RouteMatch::Operation` `"GET /users"`.
        assert_eq!(h.operation.as_deref(), Some("GET /users"), "{h:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_users_me_beats_users_id_without_x_tenant() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get(info.port, "/v1/users/me").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "me");
    let hits = fx.hits(info.id, 1).await;
    assert_eq!(hits[0].operation.as_deref(), Some("GET /users/me"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_users_id_needs_the_x_tenant_header() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let ok = get_h(info.port, "/v1/users/42", &[("x-tenant", "a")]).await;
    assert_eq!(ok.status, 200);
    let missing = get(info.port, "/v1/users/42").await;
    assert_eq!(missing.status, 404);
    let hits = fx.hits(info.id, 2).await;
    assert_eq!(hits[0].operation.as_deref(), Some("GET /users/{id}"));
    assert_ne!(hits[1].operation.as_deref(), Some("GET /users/{id}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_equal_literal_count_first_declared_wins() {
    let fx = fx(&[("specs/tie.yaml", TIE_SPEC)]).await;
    let info = fx
        .start(def(spec("specs/tie.yaml"), MockKnobs::default()))
        .await;
    let r = get(info.port, "/a/b").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "first");
    let hits = fx.hits(info.id, 1).await;
    assert_eq!(hits[0].operation.as_deref(), Some("GET /a/{x}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_required_query_param_must_be_present() {
    let fx = fx(&[("specs/search.yaml", QUERY_SPEC)]).await;
    let info = fx
        .start(def(spec("specs/search.yaml"), MockKnobs::default()))
        .await;
    assert_eq!(get(info.port, "/search").await.status, 404);
    let r = get(info.port, "/search?q=1").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_users_table_counts_five_operations_no_examples() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    assert_eq!((info.operations, info.examples), (5, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_no_route_is_a_404_problem_with_latency() {
    let fx = users().await;
    let info = fx.start_users(knobs(250, 0.0)).await;
    let t = Instant::now();
    let r = get(info.port, "/v1/nope").await;
    assert!(t.elapsed().as_millis() >= 250, "{:?}", t.elapsed());
    assert_eq!(r.status, 404);
    assert_eq!(r.header("content-type"), Some("application/problem+json"));
    // AC-04.a: body JSON equal to the `mock.no_route` problem.
    assert_eq!(r.json(), no_route_nope());
    let hit = &fx.hits(info.id, 1).await[0];
    assert_eq!(hit.source, MockHitSource::NoRoute);
    assert_eq!(hit.operation, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_wrong_method_is_405_with_sorted_allow() {
    let fx = users().await;
    let info = fx.start_users(knobs(250, 0.0)).await;
    let t = Instant::now();
    let r = http(info.port, "PUT", "/v1/users/42", &[], None).await;
    assert!(t.elapsed().as_millis() >= 250, "{:?}", t.elapsed());
    assert_eq!(r.status, 405);
    assert_eq!(r.header("allow"), Some("DELETE, GET"));
    assert_eq!(r.json()["code"], "mock.method_not_allowed");
    let hit = &fx.hits(info.id, 1).await[0];
    assert_eq!(hit.source, MockHitSource::MethodNotAllowed);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_missing_required_header_is_no_route_naming_it() {
    let fx = users().await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get(info.port, "/v1/users/42").await;
    assert_eq!(r.status, 404);
    let body = r.json();
    assert_eq!(body["code"], "mock.no_route");
    let detail = body["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("X-Tenant"), "{detail}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_empty_table_answers_every_request_no_route() {
    let fx = users().await;
    let (empty, _) = fx
        .engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Empty", None)
        .await
        .unwrap();
    let info = fx
        .start(def(
            MockSource::Collection { id: empty },
            MockKnobs::default(),
        ))
        .await;
    for (method, path) in [("GET", "/v1/users"), ("POST", "/users"), ("GET", "/x")] {
        let r = http(info.port, method, path, &[], None).await;
        assert_eq!(r.status, 404, "{method} {path}");
        assert_eq!(r.json()["code"], "mock.no_route");
    }
    let hits = fx.hits(info.id, 3).await;
    assert!(hits.iter().all(|h| h.source == MockHitSource::NoRoute));
}

fn example(name: &str) -> MockHitSource {
    MockHitSource::Example { name: name.into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_query_constraint_picks_the_example_else_the_operation() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    assert_eq!(get(info.port, "/v1/users?page=1").await.status, 200);
    assert_eq!(get(info.port, "/v1/users?page=2").await.status, 200);
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    let hits = e.fx.hits(info.id, 3).await;
    assert_eq!(hits[0].source, example("page 1"));
    for h in &hits[1..] {
        assert_eq!(h.source, MockHitSource::SpecExample, "{h:?}");
        assert_eq!(h.operation.as_deref(), Some("GET /users"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_example_beats_the_operation() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let r = http(info.port, "POST", "/v1/users", &[], None).await;
    assert_eq!(r.status, 201);
    assert_eq!(r.json(), serde_json::json!({"id": 9, "name": "Saved"}));
    assert_eq!(
        e.fx.hits(info.id, 1).await[0].source,
        example("201 Created")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_header_constraint_and_example_template_in_allow() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let up = get_h(info.port, "/v1/health", &[("x-probe", "on")]).await;
    assert_eq!(up.status, 200);
    let bare = get(info.port, "/v1/health").await;
    assert_eq!(bare.status, 404);
    assert_eq!(bare.json()["code"], "mock.no_route");
    let post = http(info.port, "POST", "/v1/health", &[], None).await;
    assert_eq!(post.status, 405);
    assert_eq!(post.header("allow"), Some("GET"));
    let hits = e.fx.hits(info.id, 3).await;
    assert_eq!(hits[0].source, example("up"));
    assert_eq!(hits[1].source, MockHitSource::NoRoute);
    assert_eq!(hits[2].source, MockHitSource::MethodNotAllowed);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_more_constraints_win_then_list_order() {
    let e = scenario_e().await;
    let probes = e.add_collection("Probes").await;
    let x_a = || vec![kv("X-A", "1")];
    let a = add_request(&e.fx, probes, "Probe A", "{{baseUrl}}/probe", vec![], x_a()).await;
    let b = add_request(
        &e.fx,
        probes,
        "Probe B",
        "{{baseUrl}}/probe",
        vec![],
        vec![kv("X-A", "1"), kv("X-B", "1")],
    )
    .await;
    let c = add_request(&e.fx, probes, "Tie C", "{{baseUrl}}/tie", vec![], x_a()).await;
    let d = add_request(&e.fx, probes, "Tie D", "{{baseUrl}}/tie", vec![], x_a()).await;
    for (req, name) in [(a, "a"), (b, "b"), (c, "c"), (d, "d")] {
        save_example(&e.fx, req, name).await;
    }
    let info =
        e.fx.start(def(
            MockSource::Collection { id: probes },
            MockKnobs::default(),
        ))
        .await;
    get_h(info.port, "/probe", &[("X-A", "1"), ("X-B", "1")]).await;
    get_h(info.port, "/probe", &[("X-A", "1")]).await;
    get_h(info.port, "/tie", &[("X-A", "1")]).await;
    let hits = e.fx.hits(info.id, 3).await;
    assert_eq!(hits[0].source, example("b"));
    assert_eq!(hits[1].source, example("a"));
    assert_eq!(hits[2].source, example("c"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_three_examples_and_collection_source_without_spec() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    assert_eq!(info.examples, 3);
    let only =
        e.fx.start(def(
            MockSource::Collection { id: e.collection },
            MockKnobs::default(),
        ))
        .await;
    let up = get_h(only.port, "/health", &[("x-probe", "on")]).await;
    assert_eq!(up.status, 200);
    assert_eq!(up.text(), "ok");
    assert_eq!(get(only.port, "/users/42").await.status, 404);
    let hits = e.fx.hits(only.id, 2).await;
    assert_eq!(hits[0].source, example("up"));
    assert_eq!(hits[1].source, MockHitSource::NoRoute);
}
