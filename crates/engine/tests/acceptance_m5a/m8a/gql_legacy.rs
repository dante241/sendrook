//! AC-06.a–f: protocol choice and the legacy `graphql-ws` (subscriptions-transport-ws)
//! dialect.

use sendrook_engine::fixture::graphql_ws::GqlOptions;
use sendrook_model::{CloseBy, GraphqlWsProtocol, MessageDir, MessageKind};
use serde_json::json;

use super::support::*;

fn legacy_only() -> GqlOptions {
    GqlOptions {
        accept: vec!["graphql-ws"],
        ..GqlOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_offered_protocols_follow_the_setting() {
    let fx = dialects().await;
    for (i, (protocol, want)) in [
        (
            GraphqlWsProtocol::Auto,
            vec!["graphql-transport-ws", "graphql-ws"],
        ),
        (GraphqlWsProtocol::TransportWs, vec!["graphql-transport-ws"]),
        (GraphqlWsProtocol::Legacy, vec!["graphql-ws"]),
    ]
    .into_iter()
    .enumerate()
    {
        fx.gql_spec(fx.ids.prices, |s| s.protocol = protocol).await;
        let (mut live, _) = fx.open(&format!("t{i}"), fx.ids.prices).await;
        let shakes = fx.gql.handshakes();
        assert_eq!(shakes[i].offered, want, "{protocol:?}");
        live.handle.close(None, None).await.unwrap();
        live.closed().await;
    }
    let shakes = fx.gql.handshakes();
    let _ = fx.open("legacy", fx.ids.prices_legacy).await;
    assert_eq!(fx.gql.handshakes()[shakes.len()].offered, ["graphql-ws"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_server_picks_graphql_ws_start_frame() {
    let fx = with_gql(legacy_only()).await;
    let (mut live, hs) = fx.open("t", fx.ids.prices).await;
    assert_eq!(hs.subprotocol.as_deref(), Some("graphql-ws"));
    live.message(row(MessageDir::Received, MessageKind::Data, "data"))
        .await;
    let frames = fx.gql.frames();
    assert_eq!(json(&frames[0])["type"], "connection_init");
    let start = json(&frames[1]);
    assert_eq!(start["id"], "1");
    assert_eq!(start["type"], "start");
    assert_eq!(start["payload"]["query"], ON_PRICE);
    assert_eq!(start["payload"]["operationName"], "OnPrice");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_data_and_ka_rows() {
    let fx = with_gql(legacy_only()).await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    let data = live
        .message(row(MessageDir::Received, MessageKind::Data, "data"))
        .await;
    assert_eq!(data.op_id.as_deref(), Some("1"));
    assert_eq!(
        data.preview,
        r#"{"data":{"price":{"value":101,"at":"t1"}}}"#
    );
    let all = live.messages();
    let ka = all
        .iter()
        .any(row(MessageDir::Received, MessageKind::Ping, "ka"));
    if !ka {
        live.message(row(MessageDir::Received, MessageKind::Ping, "ka"))
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_legacy_close_sends_stop_then_1000() {
    let fx = with_gql(legacy_only()).await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    live.message(row(MessageDir::Received, MessageKind::Data, "data"))
        .await;
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed_within(CANCEL_MAX).await;
    assert_eq!(by, CloseBy::Client);
    eventually(|| !fx.gql.closes().is_empty(), "the close frame").await;
    assert_eq!(
        json(fx.gql.frames().last().unwrap()),
        json!({"id": "1", "type": "stop"})
    );
    assert_eq!(fx.gql.closes()[0].0, 1000);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_no_subprotocol_speaks_transport_ws() {
    let fx = with_gql(GqlOptions {
        accept: vec![],
        ..GqlOptions::default()
    })
    .await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    live.message(row(MessageDir::Sent, MessageKind::Text, "subscribe"))
        .await;
    eventually(|| fx.gql.frames().len() >= 2, "the subscribe frame").await;
    assert_eq!(json(&fx.gql.frames()[1])["type"], "subscribe");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_legacy_connection_error_is_subscription_error() {
    let fx = dialects().await;
    fx.gql_spec(fx.ids.prices_legacy, |s| {
        s.init_payload = r#"{"token": "bad"}"#.into()
    })
    .await;
    let (code, args) = fx.failure("t", fx.ids.prices_legacy).await;
    assert_eq!(code, "graphql.subscription_error");
    assert_eq!(arg(&args, "message"), Some("Forbidden"));
}
