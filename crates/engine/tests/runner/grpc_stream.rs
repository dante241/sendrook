//! Streaming gRPC sessions: server stream, client stream and bidi through `open_session`,
//! `SessionHandle::{send, end_stream}` and closing mid-stream.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, MessageDir, MessageKind, SessionEvent, SessionMessage};
use serde_json::{Value, json};

use crate::grpc_services::rpc_fx::*;

fn is_data(m: &SessionMessage) -> bool {
    m.dir == MessageDir::Received && m.kind == MessageKind::Data
}

fn reply(m: &SessionMessage) -> Value {
    serde_json::from_str(&m.preview).unwrap_or_else(|e| panic!("{e}: {}", m.preview))
}

fn is_closed(e: &SessionEvent) -> bool {
    matches!(e, SessionEvent::Closed { .. })
}

fn is_status(e: &SessionEvent) -> bool {
    matches!(e, SessionEvent::Status(_))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_server_stream_three_data_messages_in_order() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.stream).await;
    let events = live.until(is_closed).await;
    let received: Vec<SessionMessage> = (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) if m.dir == MessageDir::Received => Some(m.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(received.len(), 3, "{events:?}");
    assert!(received.iter().all(is_data), "{received:?}");
    let texts: Vec<Value> = received
        .iter()
        .map(|m| reply(m)["message"].clone())
        .collect();
    assert_eq!(
        texts,
        [
            json!("Hello Sendrook (1)"),
            json!("Hello Sendrook (2)"),
            json!("Hello Sendrook (3)")
        ]
    );
    assert!(received.windows(2).all(|w| w[0].seq < w[1].seq));
    let at: Vec<u64> = received.iter().map(|m| m.at_unix_us).collect();
    assert!(at.windows(2).all(|w| w[0] <= w[1]), "{at:?}");
    // The server sends 100 ms apart; a busy runner may record one message late, which
    // shrinks one gap, but a batched delivery would put all three at the same instant.
    assert!(at[2] - at[0] >= 100_000, "{at:?}");

    let status = events
        .iter()
        .position(|e| matches!(e, SessionEvent::Status(s) if s.code == 0));
    let status = status.expect("a Status 0");
    let last_data = events
        .iter()
        .rposition(|e| matches!(e, SessionEvent::Message(m) if is_data(m)));
    assert!(status > last_data.unwrap());
    assert!(matches!(events.last(), Some(SessionEvent::Closed { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_client_stream_replies_once_after_end_stream() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.collect).await;
    for name in ["b", "c"] {
        let text = json!({ "name": name }).to_string();
        live.handle.send(json_msg(&text)).await.unwrap();
    }
    live.handle.end_stream().await.unwrap();
    let events = live.until(is_closed).await;
    let replies: Vec<Value> = (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) if is_data(m) => Some(reply(m)),
            _ => None,
        })
        .collect();
    assert_eq!(replies.len(), 1, "{events:?}");
    assert_eq!(replies[0]["message"], "Hello a, b, c");
    assert_eq!(replies[0]["count"], "3");
    let names: Vec<Value> = fx.grpc.calls()[0].messages.clone();
    assert_eq!(
        names,
        [
            json!({"name": "a"}),
            json!({"name": "b"}),
            json!({"name": "c"})
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_bidi_answers_each_send_before_the_next() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    for name in ["x", "y"] {
        let text = json!({ "name": name }).to_string();
        live.handle.send(json_msg(&text)).await.unwrap();
        let m = live.message(is_data).await;
        assert_eq!(reply(&m)["message"], format!("Hello {name}"));
    }
    live.handle.end_stream().await.unwrap();
    let status = live.status().await;
    assert_eq!(status.code, 0);
    live.closed().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_send_on_unary_or_server_stream_is_receive_only() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "slow"}"#)
        .await;
    for (tab, id) in [("u", fx.ids.say_hello), ("s", fx.ids.stream)] {
        let live = fx.live(tab, id).await;
        let sent = live.handle.send(json_msg(r#"{"name": "z"}"#)).await;
        assert_eq!(err_of(sent).0, "session.receive_only", "{tab}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_close_mid_stream_cancels_on_the_server() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.stream).await;
    live.message(is_data).await;
    let started = Instant::now();
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed().await;
    assert!(started.elapsed() <= CANCEL_MAX, "{:?}", started.elapsed());
    assert_eq!(by, CloseBy::Client);
    eventually(
        || fx.grpc.calls().first().is_some_and(|c| c.cancelled),
        "the server to see the stream reset",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_second_end_stream_is_a_no_op() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    live.handle.end_stream().await.unwrap();
    // The first `EndStream` has taken effect: the server answered with its status.
    let events = live.until(is_closed).await;
    assert!(events.iter().any(is_status), "{events:?}");

    live.handle.end_stream().await.unwrap();
    let late = tokio::time::timeout(Duration::from_millis(200), live.rx.recv()).await;
    assert!(!matches!(late, Ok(Some(_))), "a new event: {late:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_g_invalid_json_in_bidi_keeps_the_session_open() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.chat).await;
    let bad = live.handle.send(json_msg(r#"{"name": "#)).await;
    assert_eq!(err_of(bad).0, "grpc.message_invalid");
    // Still open: the refused send ends nothing (no `Closed` follows it).
    live.drain(Duration::from_millis(200)).await;
    assert!(!live.seen.iter().any(is_closed), "{:?}", live.seen);
    live.handle
        .send(json_msg(r#"{"name": "x"}"#))
        .await
        .unwrap();
    let m = live.message(is_data).await;
    assert_eq!(reply(&m)["message"], "Hello x");
}
