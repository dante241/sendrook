//! AC-19: saved examples as mock routes (scenario E): spec source with the linked
//! collection's examples, collection source, `MockDef.collection`, oversized bodies,
//! values that never become constraints, and CORS/framing headers of an example.

use std::fs;

use sendrook_model::{ExampleBody, MockHitSource, MockKnobs, MockSource};

use super::support::*;

fn example(name: &str) -> MockHitSource {
    MockHitSource::Example { name: name.into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_spec_source_counts_operations_and_linked_examples() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    assert_eq!((info.operations, info.examples), (5, 3));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_saved_examples_answer_their_routes() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let page = get(info.port, "/v1/users?page=1").await;
    assert_eq!(page.body, br#"[{"id":1,"name":"Page One"}]"#);
    let created = http(info.port, "POST", "/v1/users", &[], None).await;
    assert_eq!(created.status, 201);
    assert_eq!(created.body, br#"{"id":9,"name":"Saved"}"#);
    let hit = &e.fx.hits(info.id, 1).await[0];
    assert_eq!(hit.source, example("page 1"));
    assert_eq!(hit.operation.as_deref(), Some("GET /users"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_unlinked_request_example_needs_its_header_not_authorization() {
    let e = scenario_e().await;
    let info = e.fx.start_users(MockKnobs::default()).await;
    let up = get_h(info.port, "/v1/health", &[("X-Probe", "on")]).await;
    assert_eq!(up.status, 200);
    assert_eq!(up.header("content-type"), Some("text/plain"));
    assert_eq!(up.body, b"ok");
    let hit = &e.fx.hits(info.id, 1).await[0];
    assert_eq!(hit.operation, None);
    let auth_only = get_h(info.port, "/v1/health", &[("Authorization", "Bearer x")]).await;
    assert_eq!(auth_only.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_collection_source_and_collection_override() {
    let e = scenario_e().await;
    let only =
        e.fx.start(def(
            MockSource::Collection { id: e.collection },
            MockKnobs::default(),
        ))
        .await;
    assert_eq!((only.operations, only.examples), (0, 3));
    assert_eq!(get(only.port, "/users/42").await.status, 404);
    let other = e.add_collection("Other").await;
    let one = add_request(&e.fx, other, "One", "{{baseUrl}}/one", vec![], vec![]).await;
    save_example(&e.fx, one, "one").await;
    let mut d = def(spec(USERS), MockKnobs::default());
    d.collection = Some(other);
    let info = e.fx.start(d).await;
    assert_eq!(info.examples, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_oversized_example_body_is_skipped_with_a_warning() {
    let e = scenario_e().await;
    let ws = e.fx.model();
    let created = ws
        .examples
        .values()
        .find(|x| x.name == "201 Created")
        .expect("example 201 Created");
    let ExampleBody::File { path } = &created.response.body;
    let limit = sendrook_model::MOCK_EXAMPLE_LIMIT as usize;
    fs::write(e.fx.path(path), vec![b'x'; limit + 1]).unwrap();
    let info = e.fx.start_users(MockKnobs::default()).await;
    let skipped: Vec<_> = info
        .warnings
        .iter()
        .filter(|w| w.code == "mock.example_skipped")
        .collect();
    assert_eq!(skipped.len(), 1, "{:?}", info.warnings);
    assert_eq!(
        skipped[0].args,
        args(&[("name", "201 Created"), ("reason", "too_large")])
    );
    assert_eq!(info.examples, 2);
    assert_eq!(get(info.port, "/v1/users?page=1").await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_f_disabled_templated_auto_and_sensitive_values_are_no_constraints() {
    let e = scenario_e().await;
    let loose = e.add_collection("Loose").await;
    e.fx.set_var(loose, "x", "1").await;
    let req = add_request(
        &e.fx,
        loose,
        "Loose",
        "{{baseUrl}}/loose",
        vec![off("page", "1"), kv("q", "{{x}}")],
        vec![
            off("X-Off", "1"),
            kv("X-Var", "{{x}}"),
            kv("Authorization", "Bearer x"),
        ],
    )
    .await;
    save_example(&e.fx, req, "loose").await;
    let info =
        e.fx.start(def(
            MockSource::Collection { id: loose },
            MockKnobs::default(),
        ))
        .await;
    // A bare request (no query, no headers, no auto headers) matches.
    let r = get(info.port, "/loose").await;
    assert_eq!(r.status, 200);
    assert_eq!(e.fx.hits(info.id, 1).await[0].source, example("loose"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_g_cors_header_of_the_mock_wins_and_framing_is_the_mocks() {
    let E { fx, .. } = scenario_e().await;
    let fx = fx
        .reopen(|ws| {
            let up = ws
                .examples
                .values_mut()
                .find(|x| x.name == "up")
                .expect("example up");
            let headers = &mut up.response.headers;
            headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-length"));
            headers.push((
                "Access-Control-Allow-Origin".into(),
                "https://x.test".into(),
            ));
            headers.push(("Content-Length".into(), "999".into()));
        })
        .await;
    let info = fx.start_users(MockKnobs::default()).await;
    let r = get_h(info.port, "/v1/health", &[("X-Probe", "on")]).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.all("access-control-allow-origin"), vec!["*"]);
    assert_eq!(r.body, b"ok");
}
