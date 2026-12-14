//! AC-09: error status, deadline, oversized and compressed replies.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, RequestEdit};
use serde_json::Value;

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_error_status_is_an_event_not_an_error() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "fail"}"#)
        .await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let status = live.status().await;
    assert_eq!(status.code, 3);
    assert_eq!(status.name, "INVALID_ARGUMENT");
    assert_eq!(status.message, "name must not be fail");
    let details: Value = serde_json::from_str(status.details_json.as_deref().unwrap()).unwrap();
    assert_eq!(details["code"], 3, "{details}");
    let (code, _, by) = live.closed().await;
    assert_eq!(code, Some(3));
    assert_eq!(by, CloseBy::Server);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_deadline_sent_and_exceeded() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "slow"}"#)
        .await;
    fx.set_timeout(fx.ids.say_hello, 500).await;
    let at = Instant::now();
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let status = live.status().await;
    assert!(
        at.elapsed() <= Duration::from_millis(1500),
        "{:?}",
        at.elapsed()
    );
    assert_eq!(status.code, 4);
    assert_eq!(status.name, "DEADLINE_EXCEEDED");
    let md = &fx.grpc.calls()[0].metadata;
    assert_eq!(values(md, "grpc-timeout"), ["500m"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_no_timeout_no_header() {
    let fx = rpc().await;
    fx.set_timeout(fx.ids.say_hello, 0).await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    live.closed().await;
    let md = &fx.grpc.calls()[0].metadata;
    assert!(values(md, "grpc-timeout").is_empty(), "{md:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_reply_over_16_mib_is_too_large() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "big"}"#).await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "grpc.message_too_large");
    assert_eq!(detail.get("max").map(String::as_str), Some("16777216"));
    assert!(detail.contains_key("bytes"), "{detail:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_compressed_reply_unsupported() {
    let fx = rpc().await;
    fx.edit(
        fx.ids.say_hello,
        RequestEdit::Headers(vec![kv("x-compress", "1")]),
    )
    .await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "grpc.compression_unsupported");
    assert_eq!(detail.get("encoding").map(String::as_str), Some("gzip"));
}
