//! AC-13.a–j: keep-alive, lost broker, reconnect with or without the broker's session,
//! server DISCONNECT and user close.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::mqtt::MqttOptions;
use sendrook_model::{CloseBy, MessageDir, MessageKind};

use super::support::*;

fn no_ping_resp() -> MqttOptions {
    MqttOptions {
        no_ping_resp: true,
        ..MqttOptions::default()
    }
}

fn slow_publishes(fx: &Fx) -> Vec<sendrook_engine::fixture::mqtt::MqttRecord> {
    fx.packets("PUBLISH")
        .into_iter()
        .filter(|p| p.topic.as_deref() == Some("sensors/slow"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_pingreq_after_one_quiet_second() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.keep_alive_s = Some(1))
        .await;
    let mut live = fx.open_bare("t").await;
    let opened = live.opened_at.unwrap();
    live.message(row(MessageDir::Sent, MessageKind::Ping, "PINGREQ"))
        .await;
    let after = opened.elapsed();
    assert!(
        after >= Duration::from_millis(900) && after <= Duration::from_millis(1700),
        "{after:?}"
    );
    live.message(row(MessageDir::Received, MessageKind::Pong, "PINGRESP"))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_missing_pingresp_reconnects_and_fires_the_will() {
    let fx = with_broker(no_ping_resp()).await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.keep_alive_s = Some(1))
        .await;
    let mut live = fx.open_bare("t").await;
    let opened = live.opened_at.unwrap();
    assert_eq!(live.reconnecting().await, (1, 1000));
    let after = opened.elapsed();
    assert!(
        after >= Duration::from_millis(1400) && after <= Duration::from_millis(2500),
        "{after:?}"
    );
    eventually(|| !fx.mqtt.wills().is_empty(), "will").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.mqtt.wills().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_missing_pingresp_without_reconnect_closes() {
    let fx = with_broker(no_ping_resp()).await;
    fx.mqtt_spec(fx.ids.sensors, |s| {
        s.keep_alive_s = Some(1);
        s.reconnect = Some(false);
    })
    .await;
    let mut live = fx.open_bare("t").await;
    let (code, args) = live.closed_by_error().await;
    assert_eq!(code, "mqtt.ping_timeout");
    assert_eq!(arg(&args, "ms"), Some("1500"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_keep_alive_zero_never_pings() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.keep_alive_s = Some(0))
        .await;
    let mut live = fx.open_bare("t").await;
    let ping = live
        .message_within(
            Duration::from_secs(2),
            row(MessageDir::Sent, MessageKind::Ping, "PINGREQ"),
        )
        .await;
    assert!(ping.is_none(), "{ping:?}");
    assert!(fx.packets("PINGREQ").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_reconnect_resubscribes_with_back_off() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.wait_packets("SUBSCRIBE", 1).await;
    fx.mqtt.kill();
    assert_eq!(live.reconnecting().await, (1, 1000));
    fx.mqtt.restart();
    live.opened().await;
    assert_eq!(fx.packets("CONNECT").len(), 2);
    let subs = fx.wait_packets("SUBSCRIBE", 2).await;
    assert_eq!(subs[1].filters, [("sensors/#".to_string(), 1)]);
    assert_eq!(live.open_count(), 2);

    let fx = super::support::fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.mqtt.kill();
    assert_eq!(live.reconnecting().await, (1, 1000));
    assert_eq!(live.reconnecting().await, (2, 2000));
    fx.mqtt.restart();
    live.opened().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_kept_session_resends_unacked_publish_with_dup() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.clean_start = Some(false))
        .await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.wait_packets("SUBSCRIBE", 1).await;
    live.handle
        .publish(publish("sensors/slow", "x", 1, false))
        .await
        .unwrap();
    eventually(|| slow_publishes(&fx).len() == 1, "first PUBLISH").await;
    fx.mqtt.kill();
    live.reconnecting().await;
    fx.mqtt.restart();
    live.opened().await;
    eventually(|| slow_publishes(&fx).len() == 2, "resent PUBLISH").await;
    let all = slow_publishes(&fx);
    assert!(all[1].dup);
    assert_eq!(all[1].packet_id, all[0].packet_id);
    live.drain_for(Duration::from_millis(300)).await;
    assert_eq!(fx.packets("SUBSCRIBE").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_g_clean_start_drops_unacked_publish_with_a_row() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    live.handle
        .publish(publish("sensors/slow", "x", 1, false))
        .await
        .unwrap();
    eventually(|| slow_publishes(&fx).len() == 1, "PUBLISH").await;
    let id = slow_publishes(&fx)[0].packet_id;
    fx.mqtt.kill();
    live.reconnecting().await;
    fx.mqtt.restart();
    live.opened().await;
    let lost = live
        .message(row(MessageDir::Info, MessageKind::Ack, "mqtt.publish_lost"))
        .await;
    assert_eq!(lost.packet_id, id);
    live.drain_for(Duration::from_millis(300)).await;
    assert_eq!(slow_publishes(&fx).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_h_server_disconnect_closes_without_reconnecting() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.mqtt.server_disconnect();
    let (_, _, by) = live.closed().await;
    assert_eq!(by, CloseBy::Server);
    live.drain_for(Duration::from_secs(2)).await;
    assert_eq!(live.reconnects(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_i_user_close_sends_disconnect_and_no_will() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    let started = Instant::now();
    live.handle.close(None, None).await.unwrap();
    let (_, _, by) = live.closed_within(CANCEL_MAX).await;
    assert_eq!(by, CloseBy::Client);
    assert!(started.elapsed() <= CANCEL_MAX);
    fx.wait_packets("DISCONNECT", 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.mqtt.wills().is_empty(), "{:?}", fx.mqtt.wills());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_j_no_reconnect_and_lost_broker_closes_by_error() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.reconnect = Some(false))
        .await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.mqtt.kill();
    let (_, _, by) = live.closed().await;
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
    assert_eq!(live.reconnects(), 0);
}
