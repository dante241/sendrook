//! AC-08: server, client and bidi streaming calls.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, MessageDir, MessageKind, SessionEvent, SessionMessage};
use serde_json::Value;

use super::support::*;

fn reply(m: &SessionMessage) -> Value {
    serde_json::from_str(&m.preview).unwrap_or_else(|e| panic!("{e}: {}", m.preview))
}

fn is_data(m: &SessionMessage) -> bool {
    m.kind == MessageKind::Data && m.dir == MessageDir::Received
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_server_stream_three_messages_in_order() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.stream).await;
    let events = live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
    let data: Vec<SessionMessage> = events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Message(m) if is_data(m) => Some(m.clone()),
            _ => None,
        })
        .collect();
    let texts: Vec<Value> = data.iter().map(|m| reply(m)["message"].clone()).collect();
    assert_eq!(
        texts,
        [
            "Hello Sendrook (1)",
            "Hello Sendrook (2)",
            "Hello Sendrook (3)"
        ]
    );
    assert!(data.windows(2).all(|w| w[0].seq < w[1].seq));
    assert!(data.windows(2).all(|w| w[0].at_unix_us < w[1].at_unix_us));
    // The server sends 100 ms apart; a busy runner may record one message late, which
    // shrinks one gap, but a batched delivery would put all three at the same instant.
    assert!(data[2].at_unix_us - data[0].at_unix_us >= 100_000);
    let status_at = events
        .iter()
        .position(|e| matches!(e, SessionEvent::Status(s) if s.code == 0))
        .expect("status 0");
    let last_data = events
        .iter()
        .rposition(|e| matches!(e, SessionEvent::Message(m) if is_data(m)))
        .unwrap();
    assert!(status_at > last_data);
    assert!(matches!(events.last(), Some(SessionEvent::Closed { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_client_stream_collects_after_end_stream() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.collect).await;
    live.handle.send(json_msg(r#"{"name":"b"}"#)).await.unwrap();
    live.handle.send(json_msg(r#"{"name":"c"}"#)).await.unwrap();
    live.handle.end_stream().await.unwrap();
    let m = live.message(is_data).await;
    let v = reply(&m);
    assert_eq!(v["message"], "Hello a, b, c");
    assert_eq!(v["count"], "3");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_bidi_answers_each_send_then_ends() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    live.handle.send(json_msg(r#"{"name":"x"}"#)).await.unwrap();
    let m = live.message(is_data).await;
    assert_eq!(reply(&m)["message"], "Hello x");
    live.handle.send(json_msg(r#"{"name":"y"}"#)).await.unwrap();
    let m = live.message(is_data).await;
    assert_eq!(reply(&m)["message"], "Hello y");
    live.handle.end_stream().await.unwrap();
    assert_eq!(live.status().await.code, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_send_on_unary_or_server_stream_is_receive_only() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "slow"}"#)
        .await;
    fx.set_message(fx.ids.stream, r#"{"name": "s", "times": 40}"#)
        .await;
    for (tab, id) in [("u", fx.ids.say_hello), ("s", fx.ids.stream)] {
        let live = fx.live(tab, id).await;
        let (code, _) = err_of(live.handle.send(json_msg(r#"{"name":"z"}"#)).await);
        assert_eq!(code, "session.receive_only", "{tab}");
        live.handle.close(None, None).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_close_mid_stream_cancels() {
    let fx = rpc().await;
    fx.set_message(fx.ids.stream, r#"{"name": "s", "times": 40}"#)
        .await;
    let mut live = fx.live("t", fx.ids.stream).await;
    live.message(is_data).await;
    let at = Instant::now();
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed().await;
    assert!(at.elapsed() <= CANCEL_MAX, "{:?}", at.elapsed());
    assert_eq!(by, CloseBy::Client);
    let grpc = &fx.grpc;
    eventually(
        || grpc.calls().iter().any(|c| c.cancelled),
        "the server to see the stream reset",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_second_end_stream_is_ignored() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    live.handle.send(json_msg(r#"{"name":"x"}"#)).await.unwrap();
    live.message(is_data).await;
    live.handle.end_stream().await.unwrap();
    live.handle.end_stream().await.unwrap();
    live.closed().await;
    live.drain(Duration::from_millis(300)).await;
    let statuses = live
        .seen
        .iter()
        .filter(|e| matches!(e, SessionEvent::Status(_)))
        .count();
    assert_eq!(statuses, 1);
    assert!(matches!(
        live.seen.last(),
        Some(SessionEvent::Closed { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_g_invalid_json_in_bidi_keeps_the_session() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    let (code, _) = err_of(live.handle.send(json_msg(r#"{"name":"#)).await);
    assert_eq!(code, "grpc.message_invalid");
    live.handle.send(json_msg(r#"{"name":"y"}"#)).await.unwrap();
    let m = live.message(is_data).await;
    assert_eq!(reply(&m)["message"], "Hello y");
}
