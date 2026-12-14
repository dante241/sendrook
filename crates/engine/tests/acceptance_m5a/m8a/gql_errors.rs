//! AC-07.a–h: refused, silent or failing subscriptions, and requests rejected before the
//! network.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::GqlOptions;
use sendrook_model::{MessageDir, SessionEvent};
use serde_json::json;

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_modern_forbidden_init_is_subscription_rejected() {
    let fx = dialects().await;
    fx.gql_spec(fx.ids.prices, |s| {
        s.init_payload = r#"{"token": "bad"}"#.into()
    })
    .await;
    let (code, args) = fx.failure("t", fx.ids.prices).await;
    assert_eq!(code, "graphql.subscription_rejected");
    assert_eq!(arg(&args, "code"), Some("4403"));
    assert_eq!(arg(&args, "reason"), Some("Forbidden"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_no_ack_times_out_after_10_s() {
    let fx = with_gql(GqlOptions {
        no_ack: true,
        ..GqlOptions::default()
    })
    .await;
    let mut live = fx.live("t", fx.ids.prices).await;
    eventually(|| !fx.gql.frames().is_empty(), "connection_init").await;
    let init = Instant::now();
    let (_, _, by) = live.closed_within(Duration::from_secs(12)).await;
    let waited = init.elapsed();
    let (code, args) = by_error(by);
    assert_eq!(code, "graphql.ack_timeout");
    assert_eq!(arg(&args, "ms"), Some("10000"));
    assert!(waited >= ACK_MIN && waited <= ACK_MAX, "{waited:?}");
    assert_eq!(live.open_count(), 0);
    eventually(|| !fx.gql.closes().is_empty(), "the client close").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_error_message_row_then_subscription_error() {
    let fx = dialects().await;
    fx.set_query(
        fx.ids.prices,
        "subscription Boom { price { value } }",
        Some("Boom"),
        "",
    )
    .await;
    let mut live = fx.live("t", fx.ids.prices).await;
    let (code, args) = live.closed_by_error().await;
    assert_eq!(code, "graphql.subscription_error");
    assert_eq!(arg(&args, "message"), Some("boom"));
    assert!(
        live.messages()
            .iter()
            .any(|m| m.dir == MessageDir::Received && m.event.as_deref() == Some("error")),
        "{:?}",
        live.messages()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_bad_variables_fail_before_the_network() {
    let fx = dialects().await;
    fx.set_query(fx.ids.prices, ON_PRICE, Some("OnPrice"), "{bad")
        .await;
    let (code, _) = err_of(
        open_live(
            &fx.engine,
            "t",
            fx.ids.prices,
            sendrook_model::SendContext::default(),
        )
        .await,
    );
    assert_eq!(code, "graphql.variables_invalid");
    assert!(fx.gql.handshakes().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_init_payload_not_an_object() {
    let fx = dialects().await;
    for payload in ["[1]", "{bad"] {
        fx.gql_spec(fx.ids.prices, |s| s.init_payload = payload.into())
            .await;
        let (code, args) = err_of(
            open_live(
                &fx.engine,
                "t",
                fx.ids.prices,
                sendrook_model::SendContext::default(),
            )
            .await,
        );
        assert_eq!(code, "graphql.init_payload_invalid", "{payload}");
        assert!(
            args.contains_key("line") && args.contains_key("column"),
            "{args:?}"
        );
        if payload == "[1]" {
            assert_eq!(arg(&args, "line"), Some("1"));
            assert_eq!(arg(&args, "column"), Some("1"));
        }
    }
    assert!(fx.gql.handshakes().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_unknown_operation_name_before_the_network() {
    let fx = dialects().await;
    fx.set_query(fx.ids.prices, ON_PRICE, Some("Nope"), "")
        .await;
    let (code, args) = err_of(
        open_live(
            &fx.engine,
            "t",
            fx.ids.prices,
            sendrook_model::SendContext::default(),
        )
        .await,
    );
    assert_eq!(code, "graphql.operation_not_found");
    assert_eq!(arg(&args, "name"), Some("Nope"));
    assert!(fx.gql.handshakes().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_empty_init_payload_has_no_payload_key() {
    let fx = dialects().await;
    fx.gql_spec(fx.ids.prices, |s| s.init_payload = String::new())
        .await;
    let _ = fx.open("t", fx.ids.prices).await;
    assert_eq!(
        json(&fx.gql.frames()[0]),
        json!({"type": "connection_init"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_server_gone_closes_without_reconnecting() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.prices).await;
    fx.gql.kill();
    let (_, _, by) = live.closed().await;
    let _ = by_error(by);
    live.drain_for(Duration::from_secs(2)).await;
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. })),
        "{:?}",
        live.seen
    );
}
