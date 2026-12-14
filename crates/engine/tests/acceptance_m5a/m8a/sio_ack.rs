//! AC-12.a–d: Socket.IO acks: ids, ack rows, the 10 s ack timeout, server-requested acks.

use std::time::{Duration, Instant};

use sendrook_model::{MessageDir, MessageKind};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_ack_ids_count_only_ack_emits() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    for (ack, want) in [(true, Some(1)), (false, None), (true, Some(2))] {
        live.handle
            .emit(emit("join", r#"["ops"]"#, ack))
            .await
            .unwrap();
        let sent = live
            .message(row(MessageDir::Sent, MessageKind::Event, "join"))
            .await;
        assert_eq!(sent.ack_id, want);
    }
    eventually(
        || {
            fx.sio
                .frames()
                .iter()
                .filter(|f| f.starts_with("42"))
                .count()
                == 3
        },
        "three emits",
    )
    .await;
    let emits: Vec<String> = fx
        .sio
        .frames()
        .into_iter()
        .filter(|f| f.starts_with("42"))
        .collect();
    assert_eq!(
        emits,
        [
            r#"42/admin,1["join","ops"]"#,
            r#"42/admin,["join","ops"]"#,
            r#"42/admin,2["join","ops"]"#,
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_ack_row() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, true))
        .await
        .unwrap();
    let ack = live
        .message(is(MessageDir::Received, MessageKind::Ack))
        .await;
    assert_eq!(ack.ack_id, Some(1));
    assert_eq!(ack.preview, r#"["ok","ops"]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_ack_timeout_row_session_stays_open() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("slow", "[]", true)).await.unwrap();
    let sent_at = Instant::now();
    let until = sent_at + Duration::from_secs(12);
    let timeout = loop {
        let left = until.saturating_duration_since(Instant::now());
        match live.next_within(left).await {
            Some(sendrook_model::SessionEvent::Message(m))
                if m.dir == MessageDir::Info && m.kind == MessageKind::Ack =>
            {
                break m;
            }
            Some(sendrook_model::SessionEvent::Closed { by, .. }) => panic!("closed: {by:?}"),
            Some(_) => {}
            None => panic!("no ack timeout row within 12 s"),
        }
    };
    let waited = sent_at.elapsed();
    assert!(waited >= ACK_MIN && waited <= ACK_MAX, "{waited:?}");
    assert_eq!(timeout.ack_id, Some(1));
    assert_eq!(timeout.event.as_deref(), Some("sio.ack_timeout"));
    assert_eq!(timeout.preview, "");

    live.handle
        .emit(emit("join", r#"["ops"]"#, false))
        .await
        .unwrap();
    eventually(
        || {
            fx.sio
                .frames()
                .iter()
                .any(|f| f == r#"42/admin,["join","ops"]"#)
        },
        "a join after the timeout",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_server_ack_request_logged_not_answered() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("ask", "[]", false)).await.unwrap();
    let ask = live
        .message(row(MessageDir::Received, MessageKind::Event, "ask"))
        .await;
    assert_eq!(ask.ack_id, Some(7));
    live.drain_for(Duration::from_millis(300)).await;
    assert!(
        !fx.sio.frames().iter().any(|f| f.starts_with("43")),
        "{:?}",
        fx.sio.frames()
    );
}
