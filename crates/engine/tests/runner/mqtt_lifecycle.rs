//! MQTT session lifecycle: keep-alive PINGREQ/PINGRESP and its timeout, reconnecting
//! after a lost broker (back-off, resubscribe, resend or drop unacked publishes), a
//! fallen-back session staying on 3.1.1, server DISCONNECT and user close.
//!
//! The broker is `fixture::mqtt`: `no_ping_resp` never answers PINGREQ, `sensors/slow`
//! publishes get no ack, `kill()` drops every connection and refuses new ones until
//! `restart()`, `server_disconnect()` sends DISCONNECT. Lab, sessions and polling come
//! from the shared helpers in `mqtt_connect`.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::mqtt::{MqttFixture, MqttOptions, MqttRecord};
use sendrook_model::{
    CloseBy, MessageDir, MessageFormat, MessageKind, MqttPublish, OutgoingMessage, Request,
    SessionEvent, SessionMessage,
};

use crate::mqtt_connect::{Lab, Live, broker, eventually, lab, sensors, spec};

/// `Sensors` without its spec subscriptions, `keep_alive_s` as given.
fn quiet(url: &str, keep_alive_s: u16) -> Request {
    let mut r = sensors(url);
    let s = spec(&mut r);
    s.subscriptions.clear();
    s.keep_alive_s = Some(keep_alive_s);
    r
}

fn no_ping_resp() -> MqttOptions {
    MqttOptions {
        no_ping_resp: true,
        ..MqttOptions::default()
    }
}

fn slow_publish() -> MqttPublish {
    MqttPublish {
        topic: "sensors/slow".into(),
        payload: OutgoingMessage {
            format: MessageFormat::Text,
            text: "x".into(),
        },
        qos: 1,
        retain: false,
    }
}

fn is(dir: MessageDir, kind: MessageKind, event: &str) -> impl Fn(&SessionMessage) -> bool {
    let event = event.to_owned();
    move |m| m.dir == dir && m.kind == kind && m.event.as_deref() == Some(event.as_str())
}

/// The first row (read so far or next) that `pred` accepts.
async fn row(live: &mut Live, pred: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
    if let Some(m) = live.rows().into_iter().find(|m| pred(m)) {
        return m;
    }
    loop {
        if let SessionEvent::Message(m) = live.next().await
            && pred(&m)
        {
            return m;
        }
    }
}

/// Waits for `Open`; when it opened.
async fn opened(live: &mut Live) -> Instant {
    live.opened().await;
    Instant::now()
}

/// The next `Reconnecting`, as (attempt, delay_ms).
async fn reconnecting(live: &mut Live) -> (u32, u64) {
    match live
        .until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await
    {
        SessionEvent::Reconnecting { attempt, delay_ms } => (attempt, delay_ms),
        _ => unreachable!(),
    }
}

async fn closed(live: &mut Live) -> CloseBy {
    match live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await
    {
        SessionEvent::Closed { by, .. } => by,
        _ => unreachable!(),
    }
}

fn reconnects(live: &Live) -> usize {
    (live.seen.iter())
        .filter(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .count()
}

fn packets(fx: &MqttFixture, name: &str) -> Vec<MqttRecord> {
    (fx.packets().into_iter())
        .filter(|p| p.packet == name)
        .collect()
}

fn slow_publishes(fx: &MqttFixture) -> Vec<MqttRecord> {
    (packets(fx, "PUBLISH").into_iter())
        .filter(|p| p.topic.as_deref() == Some("sensors/slow"))
        .collect()
}

/// A lab with `Sensors` on `fx`.
async fn lab_with(fx: &MqttFixture) -> Lab {
    lab(vec![sensors(&fx.url())], None).await
}

/// The broker's packets named `name`, once it recorded at least `n`.
async fn wait_packets(fx: &MqttFixture, name: &str, n: usize) -> Vec<MqttRecord> {
    eventually(name, || packets(fx, name).len() >= n).await;
    packets(fx, name)
}

// ---------------------------------------------------------------- version on reconnect

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_a_fallen_back_session_reconnects_with_3_1_1_only() {
    let fx = broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    });
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert_eq!(packets(&fx, "CONNECT").len(), 2);
    fx.kill();
    reconnecting(&mut live).await;
    fx.restart();
    live.opened().await;
    let connects = packets(&fx, "CONNECT");
    let versions: Vec<u8> = connects.iter().map(|c| c.version).collect();
    assert_eq!(versions, [5, 4, 4]);
}

// ---------------------------------------------------------------- keep-alive

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_pingreq_after_one_quiet_second_and_its_pingresp() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![quiet(&fx.url(), 1)], None).await;
    // Timed from before the open, so the quiet second cannot have started earlier.
    let before_open = Instant::now();
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    row(
        &mut live,
        is(MessageDir::Sent, MessageKind::Ping, "PINGREQ"),
    )
    .await;
    let after = before_open.elapsed();
    assert!(
        after >= Duration::from_millis(1000) && after <= Duration::from_millis(1500),
        "{after:?}"
    );
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Pong, "PINGRESP"),
    )
    .await;
    assert!(!packets(&fx, "PINGREQ").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_missing_pingresp_reconnects_and_the_will_fires_once() {
    let fx = broker(no_ping_resp());
    let lab = lab(vec![quiet(&fx.url(), 1)], None).await;
    let mut live = lab.open("t", 0).await;
    let open = opened(&mut live).await;
    assert_eq!(reconnecting(&mut live).await, (1, 1000));
    let after = open.elapsed();
    assert!(
        after >= Duration::from_millis(1400) && after <= Duration::from_millis(2500),
        "{after:?}"
    );
    eventually("will", || !fx.wills().is_empty()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.wills().len(), 1, "{:?}", fx.wills());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_missing_pingresp_without_reconnect_closes_with_ping_timeout() {
    let fx = broker(no_ping_resp());
    let mut r = quiet(&fx.url(), 1);
    spec(&mut r).reconnect = Some(false);
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let CloseBy::Error { error } = closed(&mut live).await else {
        panic!("not closed by an error: {:?}", live.seen);
    };
    assert_eq!(error.code, "mqtt.ping_timeout");
    assert_eq!(error.detail.get("ms").map(String::as_str), Some("1500"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_keep_alive_zero_never_pings() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![quiet(&fx.url(), 0)], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    live.drain(Duration::from_secs(2)).await;
    let pings: Vec<_> = (live.rows().into_iter())
        .filter(|m| m.event.as_deref() == Some("PINGREQ"))
        .collect();
    assert!(pings.is_empty(), "{pings:?}");
    assert!(packets(&fx, "PINGREQ").is_empty());
}

// ---------------------------------------------------------------- reconnect

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_reconnect_backs_off_and_resubscribes() {
    let fx = broker(MqttOptions::default());
    let lab = lab_with(&fx).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    wait_packets(&fx, "SUBSCRIBE", 1).await;
    fx.kill();
    assert_eq!(reconnecting(&mut live).await, (1, 1000));
    fx.restart();
    live.opened().await;
    assert_eq!(packets(&fx, "CONNECT").len(), 2);
    let subs = wait_packets(&fx, "SUBSCRIBE", 2).await;
    assert_eq!(subs[1].filters, [("sensors/#".to_owned(), 1)]);
    assert_eq!(live.opens(), 2);

    let fx = broker(MqttOptions::default());
    let lab = lab_with(&fx).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    fx.kill();
    assert_eq!(reconnecting(&mut live).await, (1, 1000));
    assert_eq!(reconnecting(&mut live).await, (2, 2000));
    fx.restart();
    live.opened().await;
    assert_eq!(live.opens(), 2, "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_kept_session_resends_the_unacked_publish_with_dup_and_no_subscribe() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).clean_start = Some(false);
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    wait_packets(&fx, "SUBSCRIBE", 1).await;
    live.handle.publish(slow_publish()).await.unwrap();
    eventually("first PUBLISH", || slow_publishes(&fx).len() == 1).await;
    fx.kill();
    reconnecting(&mut live).await;
    fx.restart();
    live.opened().await;
    eventually("resent PUBLISH", || slow_publishes(&fx).len() == 2).await;
    let all = slow_publishes(&fx);
    assert!(!all[0].dup);
    assert!(all[1].dup, "{all:?}");
    assert!(all[0].packet_id.is_some());
    assert_eq!(all[1].packet_id, all[0].packet_id);
    live.drain(Duration::from_millis(300)).await;
    assert_eq!(packets(&fx, "SUBSCRIBE").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_g_clean_start_drops_the_unacked_publish_with_a_row() {
    let fx = broker(MqttOptions::default());
    let lab = lab_with(&fx).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    live.handle.publish(slow_publish()).await.unwrap();
    eventually("PUBLISH", || slow_publishes(&fx).len() == 1).await;
    let id = slow_publishes(&fx)[0].packet_id;
    assert!(id.is_some());
    fx.kill();
    reconnecting(&mut live).await;
    fx.restart();
    live.opened().await;
    let lost = row(
        &mut live,
        is(MessageDir::Info, MessageKind::Ack, "mqtt.publish_lost"),
    )
    .await;
    assert_eq!(lost.packet_id, id);
    live.drain(Duration::from_millis(300)).await;
    assert_eq!(slow_publishes(&fx).len(), 1);
}

// ---------------------------------------------------------------- endings

#[tokio::test(flavor = "multi_thread")]
async fn ac13_h_server_disconnect_closes_by_server_without_reconnecting() {
    let fx = broker(MqttOptions::default());
    let lab = lab_with(&fx).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    fx.server_disconnect();
    assert_eq!(closed(&mut live).await, CloseBy::Server);
    live.drain(Duration::from_secs(2)).await;
    assert_eq!(reconnects(&live), 0, "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_i_user_close_sends_disconnect_and_the_will_never_fires() {
    let fx = broker(MqttOptions::default());
    let lab = lab_with(&fx).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    let started = Instant::now();
    live.handle.close(None, None).await.unwrap();
    assert_eq!(closed(&mut live).await, CloseBy::Client);
    assert!(
        started.elapsed() <= Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    wait_packets(&fx, "DISCONNECT", 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.wills().is_empty(), "{:?}", fx.wills());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_j_lost_broker_without_reconnect_closes_by_error() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    spec(&mut r).reconnect = Some(false);
    let lab = lab(vec![r], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    fx.kill();
    let by = closed(&mut live).await;
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
    live.drain(Duration::from_millis(1500)).await;
    assert_eq!(reconnects(&live), 0, "{:?}", live.seen);
}
