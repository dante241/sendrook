//! AC-20: the demo path: write a spec, run its mock, and call it from the collection
//! generated from that spec through the engine's send pipeline.

use sendrook_engine::CancellationToken;
use sendrook_model::{Id, MockKnobs, TextMode};

use super::support::*;

/// Sends `request` in a fresh tab: status and body text.
async fn send(fx: &Fx, request: Id) -> (u16, String) {
    let tab = Id::new().to_string();
    let view = fx
        .engine
        .send_for_tab(&tab, request, Default::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("send: {}", e.code()))
        .expect("unexpected cancel");
    let page = fx
        .engine
        .response_text(&tab, TextMode::Raw, 0, 1000)
        .await
        .unwrap();
    (view.status, page.lines.join("\n"))
}

async fn demo() -> (Fx, Id, (u16, String), (u16, String)) {
    let fx = users().await;
    fx.generate(USERS).await;
    let info = fx.start_users(MockKnobs::default()).await;
    let collection = fx.id("Users API").await;
    fx.set_var(collection, "baseUrl", &format!("{}/v1", info.url))
        .await;
    let list = send(&fx, fx.id("List users").await).await;
    let create = send(&fx, fx.id("Create user").await).await;
    (fx, info.id, list, create)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_generated_collection_calls_the_mock() {
    let (_fx, _id, list, create) = Box::pin(demo()).await;
    assert_eq!(list, (200, r#"[{"id":1,"name":"Ada"}]"#.to_string()));
    assert_eq!(create, (201, r#"{"id":7,"name":"Ada"}"#.to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_mock_traffic_has_both_calls() {
    let (fx, id, _list, _create) = Box::pin(demo()).await;
    let hits = fx.hits(id, 2).await;
    let seen: Vec<_> = hits
        .iter()
        .map(|h| (h.operation.as_deref(), h.status))
        .collect();
    assert_eq!(
        seen,
        vec![(Some("GET /users"), 200), (Some("POST /users"), 201)]
    );
}
