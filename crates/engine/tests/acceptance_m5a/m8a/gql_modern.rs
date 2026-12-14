//! AC-05.a–i: a `graphql-transport-ws` subscription (`Prices`) against the default
//! graphql-ws fixture.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::GqlOptions;
use sendrook_model::{CloseBy, MessageDir, MessageKind};
use serde_json::json;

use super::support::*;

fn next_preview(i: u32) -> String {
    format!(
        r#"{{"data":{{"price":{{"value":{},"at":"t{i}"}}}}}}"#,
        100 + i
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_handshake_offers_both_protocols_with_auth() {
    let fx = dialects().await;
    let (_live, hs) = fx.open("t", fx.ids.prices).await;
    let port = fx.gql.addr.port();
    assert_eq!(hs.sent.method, "GET");
    assert_eq!(hs.sent.url, format!("ws://127.0.0.1:{port}/graphql"));
    let shakes = fx.gql.handshakes();
    assert_eq!(shakes.len(), 1);
    assert_eq!(shakes[0].path_and_query, "/graphql");
    assert_eq!(shakes[0].offered, ["graphql-transport-ws", "graphql-ws"]);
    assert_eq!(
        values(&shakes[0].headers, "sec-websocket-protocol"),
        ["graphql-transport-ws, graphql-ws"]
    );
    assert_eq!(
        values(&shakes[0].headers, "authorization"),
        [format!("Bearer {API_KEY}")]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_first_frame_is_connection_init_with_payload() {
    let fx = dialects().await;
    let _ = fx.open("t", fx.ids.prices).await;
    let frames = fx.gql.frames();
    assert_eq!(
        json(&frames[0]),
        json!({"type": "connection_init", "payload": {"token": API_KEY}})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_open_after_connection_ack() {
    let fx = dialects().await;
    let (mut live, hs) = fx.open("t", fx.ids.prices).await;
    assert_eq!(hs.subprotocol.as_deref(), Some("graphql-transport-ws"));
    // `Open` came only once the client had sent `connection_init` (the ack answers it).
    assert!(!fx.gql.frames().is_empty());
    let ack = live
        .message(row(
            MessageDir::Received,
            MessageKind::Text,
            "connection_ack",
        ))
        .await;
    assert_eq!(ack.event.as_deref(), Some("connection_ack"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_second_frame_is_subscribe_id_1() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    let sent = live
        .message(row(MessageDir::Sent, MessageKind::Text, "subscribe"))
        .await;
    assert_eq!(sent.op_id.as_deref(), Some("1"));
    // The Sent row is logged when the client writes; the server records the frame later.
    eventually(|| fx.gql.frames().len() >= 2, "the subscribe frame").await;
    let frames = fx.gql.frames();
    assert_eq!(
        json(&frames[1]),
        json!({
            "id": "1",
            "type": "subscribe",
            "payload": {"query": ON_PRICE, "operationName": "OnPrice"}
        })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_three_next_rows_in_order() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    let mut rows = vec![];
    for _ in 0..3 {
        rows.push(
            live.message(row(MessageDir::Received, MessageKind::Data, "next"))
                .await,
        );
    }
    for (i, m) in (1..=3).zip(&rows) {
        assert_eq!(m.op_id.as_deref(), Some("1"));
        assert_eq!(m.preview, next_preview(i));
    }
    assert!(rows[0].at_unix_us < rows[1].at_unix_us);
    assert!(rows[1].at_unix_us < rows[2].at_unix_us);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_close_sends_complete_then_1000() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    live.message(row(MessageDir::Received, MessageKind::Data, "next"))
        .await;
    let start = Instant::now();
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed_within(CANCEL_MAX).await;
    assert!(start.elapsed() <= CANCEL_MAX);
    assert_eq!(by, CloseBy::Client);
    eventually(|| !fx.gql.closes().is_empty(), "the close frame").await;
    let frames = fx.gql.frames();
    assert_eq!(
        json(frames.last().unwrap()),
        json!({"id": "1", "type": "complete"})
    );
    assert_eq!(fx.gql.closes()[0].0, 1000);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_g_server_complete_closes_by_server() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.prices_once).await;
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Server);
    let nexts: Vec<_> = live
        .messages()
        .into_iter()
        .filter(row(MessageDir::Received, MessageKind::Data, "next"))
        .collect();
    assert_eq!(nexts.len(), 1, "{nexts:?}");
    live.drain_for(Duration::from_millis(1500)).await;
    assert_eq!(live.reconnects(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_h_server_ping_answered_with_pong() {
    let fx = with_gql(GqlOptions {
        server_ping: true,
        ..GqlOptions::default()
    })
    .await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    live.message(row(MessageDir::Received, MessageKind::Ping, "ping"))
        .await;
    live.message(row(MessageDir::Sent, MessageKind::Pong, "pong"))
        .await;
    eventually(
        || {
            fx.gql.frames().iter().any(|f| {
                serde_json::from_str::<serde_json::Value>(f).ok() == Some(json!({"type": "pong"}))
            })
        },
        "a pong frame",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_i_send_on_a_subscription_is_cmd_unsupported() {
    let fx = dialects().await;
    let (live, _) = fx.open("t", fx.ids.prices).await;
    let (code, args) = err_of(live.handle.send(text_msg("hi")).await);
    assert_eq!(code, "session.cmd_unsupported");
    assert_eq!(arg(&args, "cmd"), Some("send"));
}
