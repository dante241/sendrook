//! AC-09.a–h: the Engine.IO / Socket.IO opening of `SIO Notifications` and `SIO root`.

use std::time::Duration;

use sendrook_engine::fixture::sio::SioOptions;
use sendrook_model::{MessageDir, MessageKind, RequestEdit, SendContext, SessionEvent};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_handshake_path_query_and_no_subprotocol() {
    let fx = dialects().await;
    let _ = fx.open("t", fx.ids.sio).await;
    let shakes = fx.sio.handshakes();
    assert_eq!(
        shakes[0].path_and_query,
        "/socket.io/?token=1&EIO=4&transport=websocket"
    );
    assert!(shakes[0].offered.is_empty(), "{:?}", shakes[0].offered);
    assert!(values(&shakes[0].headers, "sec-websocket-protocol").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_socketio_path_used_verbatim() {
    let fx = dialects().await;
    let _ = fx.open("a", fx.ids.sio_root).await;
    assert_eq!(
        fx.sio.handshakes()[0].path_and_query,
        "/socket.io/?EIO=4&transport=websocket"
    );
    fx.sio_spec(fx.ids.sio_root, |s| s.path = "/rt/".into())
        .await;
    let _ = fx.live("b", fx.ids.sio_root).await;
    eventually(|| fx.sio.handshakes().len() == 2, "second handshake").await;
    assert_eq!(
        fx.sio.handshakes()[1].path_and_query,
        "/rt/?EIO=4&transport=websocket"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_connect_packet_carries_the_auth() {
    let fx = dialects().await;
    let _ = fx.open("t", fx.ids.sio).await;
    assert_eq!(
        fx.sio.frames()[0],
        format!(r#"40/admin,{{"token":"{API_KEY}"}}"#)
    );

    let fx = dialects().await;
    let _ = fx.open("t", fx.ids.sio_root).await;
    assert_eq!(fx.sio.frames()[0], "40");

    let fx = dialects().await;
    fx.sio_spec(fx.ids.sio_root, |s| s.auth = r#"{"a":1}"#.into())
        .await;
    let _ = fx.open("t", fx.ids.sio_root).await;
    assert_eq!(fx.sio.frames()[0], r#"40{"a":1}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_one_open_after_connect_with_info_row() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    // `Open` only after the client's CONNECT.
    assert!(fx.sio.frames().iter().any(|f| f.starts_with("40/admin,")));
    let info = live.message(is(MessageDir::Info, MessageKind::Open)).await;
    assert_eq!(info.event.as_deref(), Some("/admin"));
    assert_eq!(info.preview, "s-1");
    live.drain_for(Duration::from_millis(300)).await;
    assert_eq!(live.open_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_bad_open_packet_is_open_invalid() {
    let fx = with_sio(SioOptions {
        bad_open: true,
        ..SioOptions::default()
    })
    .await;
    let mut live = fx.live("t", fx.ids.sio).await;
    let (code, _) = live.closed_by_error().await;
    assert_eq!(code, "sio.open_invalid");
    assert_eq!(live.open_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_f_refused_upgrade_is_handshake_failed() {
    let fx = with_sio(SioOptions {
        refuse_ws: true,
        ..SioOptions::default()
    })
    .await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sio, SendContext::default()).await);
    assert_eq!(code, "sio.handshake_failed");
    assert_eq!(arg(&args, "status"), Some("400"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_g_connect_error_closes_without_reconnecting() {
    let fx = dialects().await;
    fx.edit(
        fx.ids.sio_root,
        RequestEdit::Url("{{sioUrl}}/private".into()),
    )
    .await;
    let mut live = fx.live("t", fx.ids.sio_root).await;
    let (code, args) = live.closed_by_error().await;
    assert_eq!(code, "sio.connect_error");
    assert_eq!(arg(&args, "message"), Some("not authorized"));
    live.drain_for(Duration::from_millis(1500)).await;
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. }))
    );

    fx.sio_spec(fx.ids.sio, |s| s.auth = r#"{"token":"bad"}"#.into())
        .await;
    let (code, args) = fx.failure("u", fx.ids.sio).await;
    assert_eq!(code, "sio.connect_error");
    assert_eq!(arg(&args, "message"), Some("invalid token"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_h_auth_not_an_object_before_the_network() {
    let fx = dialects().await;
    fx.sio_spec(fx.ids.sio, |s| s.auth = "[1]".into()).await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sio, SendContext::default()).await);
    assert_eq!(code, "sio.auth_invalid");
    assert_eq!(arg(&args, "line"), Some("1"));
    assert_eq!(arg(&args, "column"), Some("1"));
    assert!(fx.sio.handshakes().is_empty());
}
