//! AC-13.a–c: binary events and invalid packets.

use std::time::Duration;

use sendrook_model::{MessageDir, MessageKind, SessionEvent};

use super::support::*;

const FILE_PACKET: &str = r#"451-/admin,["file",{"_placeholder":true,"num":0}]"#;

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_binary_event_one_row() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("file", "[]", false)).await.unwrap();
    let file = live
        .message(row(MessageDir::Received, MessageKind::Event, "file"))
        .await;
    assert_eq!(file.preview, r#"[{"_binary":{"size":3,"base64":"AQID"}}]"#);
    assert_eq!(file.size, 3 + FILE_PACKET.len() as u64);
    live.drain_for(Duration::from_millis(300)).await;
    let files = live
        .messages()
        .into_iter()
        .filter(|m| m.dir == MessageDir::Received && m.event.as_deref() == Some("file"))
        .count();
    assert_eq!(files, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_session_message_is_the_packet_text() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("file", "[]", false)).await.unwrap();
    let file = live
        .message(row(MessageDir::Received, MessageKind::Event, "file"))
        .await;
    let body = fx.engine.session_message("t", file.seq).unwrap();
    assert_eq!(body.data, FILE_PACKET);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_garbage_frame_is_packet_invalid() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle
        .emit(emit("garbage", "[]", false))
        .await
        .unwrap();
    let (code, args) = live.closed_by_error().await;
    assert_eq!(code, "sio.packet_invalid");
    assert_eq!(arg(&args, "preview"), Some("4zz"));
    live.drain_for(Duration::from_millis(1500)).await;
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. }))
    );
}
