//! AC-14.a–d: reconnect after the server goes away, server disconnect, client close.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, MessageDir, MessageKind};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_kill_then_restart_reconnects_with_auth() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    let first = live.message(is(MessageDir::Info, MessageKind::Open)).await;
    assert_eq!(first.preview, "s-1");
    fx.sio.kill();
    assert_eq!(live.reconnecting().await, (1, 1000));
    fx.sio.restart();
    live.opened().await;
    let second = live.message(is(MessageDir::Info, MessageKind::Open)).await;
    assert_eq!(second.preview, "s-2");
    assert_eq!(live.open_count(), 2);
    assert_eq!(fx.sio.handshakes().len(), 2);
    let connect = format!(r#"40/admin,{{"token":"{API_KEY}"}}"#);
    assert_eq!(
        fx.sio.frames().iter().filter(|f| **f == connect).count(),
        2,
        "{:?}",
        fx.sio.frames()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_server_disconnect_closes_by_server() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("bye", "[]", false)).await.unwrap();
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Server);
    live.drain_for(Duration::from_secs(2)).await;
    assert_eq!(live.reconnects(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_no_reconnect_when_disabled() {
    let fx = dialects().await;
    fx.sio_spec(fx.ids.sio, |s| s.reconnect = Some(false)).await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    fx.sio.kill();
    let (_, _, by) = live.closed().await;
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
    assert_eq!(live.reconnects(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_client_close_sends_disconnect_then_1000() {
    let fx = dialects().await;
    for (tab, id, packet) in [("a", fx.ids.sio, "41/admin,"), ("b", fx.ids.sio_root, "41")] {
        let (mut live, _) = fx.open(tab, id).await;
        let closes = fx.sio.closes().len();
        let start = Instant::now();
        live.handle.close(None, None).await.unwrap();
        let (_, _, by) = live.closed_within(CANCEL_MAX).await;
        assert!(start.elapsed() <= CANCEL_MAX);
        assert_eq!(by, CloseBy::Client);
        eventually(|| fx.sio.closes().len() > closes, "the close frame").await;
        assert_eq!(fx.sio.closes()[closes].0, 1000);
        assert_eq!(fx.sio.frames().last().map(String::as_str), Some(packet));
    }
}
