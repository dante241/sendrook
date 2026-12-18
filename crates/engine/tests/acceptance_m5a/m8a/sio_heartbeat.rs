//! AC-10.a–d: Engine.IO heartbeat (`2` → `3`) and the ping timeout.

use std::time::{Duration, Instant};

use sendrook_model::{MessageDir, MessageKind, SessionEvent};
use sendrook_test_support::sio::SioOptions;

use super::support::*;

fn silent() -> SioOptions {
    SioOptions {
        silent_ping: true,
        ..SioOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_each_ping_answered_with_pong() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    for _ in 0..3 {
        let ping = live
            .message(is(MessageDir::Received, MessageKind::Ping))
            .await;
        assert_eq!(ping.preview, "2");
        let pong = live.message(is(MessageDir::Sent, MessageKind::Pong)).await;
        assert_eq!(pong.preview, "3");
        assert!(pong.at_unix_us - ping.at_unix_us <= 1_000_000);
    }
    // The engine reports a pong as sent before the server has read it.
    eventually(
        || fx.sio.frames().iter().filter(|f| *f == "3").count() >= 3,
        "three pongs at the server",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_silent_server_reconnects_after_ping_timeout() {
    let fx = with_sio(silent()).await;
    let mut live = fx.live("t", fx.ids.sio).await;
    live.message(is(MessageDir::Info, MessageKind::Open)).await;
    let opened = Instant::now();
    let (attempt, delay_ms) = live.reconnecting().await;
    let after = opened.elapsed();
    assert_eq!((attempt, delay_ms), (1, 1000));
    assert!(
        after >= Duration::from_millis(400) && after <= Duration::from_millis(1500),
        "{after:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_silent_server_without_reconnect_is_ping_timeout() {
    let fx = with_sio(silent()).await;
    fx.sio_spec(fx.ids.sio, |s| s.reconnect = Some(false)).await;
    let (code, args) = fx.failure("t", fx.ids.sio).await;
    assert_eq!(code, "sio.ping_timeout");
    assert_eq!(arg(&args, "ms"), Some("500"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_no_pong_unasked_and_no_ping_row_before_open() {
    let fx = with_sio(silent()).await;
    fx.sio_spec(fx.ids.sio, |s| s.reconnect = Some(false)).await;
    let mut live = fx.live("t", fx.ids.sio).await;
    live.closed().await;
    assert!(
        !fx.sio.frames().iter().any(|f| f == "3"),
        "{:?}",
        fx.sio.frames()
    );

    let fx = dialects().await;
    let mut live = fx.live("t", fx.ids.sio).await;
    live.opened().await;
    live.message(is(MessageDir::Received, MessageKind::Ping))
        .await;
    let open_at = live
        .seen
        .iter()
        .position(|e| matches!(e, SessionEvent::Open { .. }))
        .unwrap();
    assert!(
        !live.seen[..open_at].iter().any(|e| matches!(
            e,
            SessionEvent::Message(m) if matches!(m.kind, MessageKind::Ping | MessageKind::Pong)
        )),
        "{:?}",
        live.seen
    );
}
