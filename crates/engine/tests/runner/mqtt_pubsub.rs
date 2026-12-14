//! MQTT pub/sub on an open session: `subscribe` / `unsubscribe` with their SUBACK and
//! UNSUBACK rows, `publish` with QoS 0/1/2 and its acks, and PUBLISH from the broker
//! (acks, binary payloads, topic aliases).
//!
//! The broker is `fixture::mqtt`: its retained store holds `sensors/temp` = `21.5`
//! (QoS 1), `forbidden/…` filters are refused, `sensors/slow` publishes get no ack.
//! Lab, sessions and polling come from the shared helpers in `mqtt_connect`.

use std::time::Duration;

use sendrook_engine::EngineError;
use sendrook_engine::fixture::mqtt::{MqttFixture, MqttOptions, MqttRecord};
use sendrook_model::{
    CloseBy, MessageDir, MessageFormat, MessageKind, MqttPublish, MqttSubscribe, OutgoingMessage,
    Request, SessionEvent, SessionMessage,
};

use crate::mqtt_connect::{Lab, Live, broker, eventually, lab, sensors, sensors_311, spec};

/// `Sensors` without its spec subscriptions.
fn bare(url: &str) -> Request {
    let mut r = sensors(url);
    spec(&mut r).subscriptions.clear();
    r
}

/// A lab with `Sensors` (bare) on the default broker, and its open session.
async fn open_bare(fx: &MqttFixture) -> (Lab, Live) {
    let lab = lab(vec![bare(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    (lab, live)
}

/// A lab with `Sensors`, open with its `sensors/#` subscription acknowledged.
async fn subscribed(fx: &MqttFixture) -> (Lab, Live) {
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "SUBACK"),
    )
    .await;
    (lab, live)
}

fn text(payload: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Text,
        text: payload.into(),
    }
}

fn publish(topic: &str, payload: &str, qos: u8, retain: bool) -> MqttPublish {
    MqttPublish {
        topic: topic.into(),
        payload: text(payload),
        qos,
        retain,
    }
}

fn subscribe(filter: &str, qos: u8) -> MqttSubscribe {
    MqttSubscribe {
        filter: filter.into(),
        qos,
    }
}

fn is(dir: MessageDir, kind: MessageKind, event: &str) -> impl Fn(&SessionMessage) -> bool {
    let event = event.to_owned();
    move |m| m.dir == dir && m.kind == kind && m.event.as_deref() == Some(event.as_str())
}

/// A PUBLISH row in direction `dir` on `topic`.
fn publish_row(dir: MessageDir, topic: &str) -> impl Fn(&SessionMessage) -> bool {
    let topic = topic.to_owned();
    move |m| {
        m.dir == dir
            && m.event.as_deref() == Some("PUBLISH")
            && m.topic.as_deref() == Some(topic.as_str())
    }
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

/// Reads events for `wait`; whether a row `pred` accepts arrived.
async fn row_within(
    live: &mut Live,
    wait: Duration,
    pred: impl Fn(&SessionMessage) -> bool,
) -> Option<SessionMessage> {
    let before = live.rows().len();
    live.drain(wait).await;
    live.rows().into_iter().skip(before).find(|m| pred(m))
}

fn packets(fx: &MqttFixture, name: &str) -> Vec<MqttRecord> {
    (fx.packets().into_iter())
        .filter(|p| p.packet == name)
        .collect()
}

fn publishes(fx: &MqttFixture, topic: &str) -> Vec<MqttRecord> {
    (packets(fx, "PUBLISH").into_iter())
        .filter(|p| p.topic.as_deref() == Some(topic))
        .collect()
}

/// The broker's first `n` packets named `name`, once it recorded them.
async fn wait_packets(fx: &MqttFixture, name: &str, n: usize) -> Vec<MqttRecord> {
    eventually(name, || packets(fx, name).len() >= n).await;
    packets(fx, name)
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

fn refused(r: Result<(), EngineError>) -> EngineError {
    r.expect_err("expected an error")
}

/// The error a session closed with.
async fn closed_by_error(live: &mut Live) -> String {
    let closed = live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
    match closed {
        SessionEvent::Closed {
            by: CloseBy::Error { error },
            ..
        } => error.code,
        other => panic!("not closed by an error: {other:?}"),
    }
}

async fn ok(r: impl Future<Output = Result<(), EngineError>>) {
    if let Err(e) = r.await {
        panic!("{} {:?}", e.code(), e.args());
    }
}

// ---------------------------------------------------------------- subscribe

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_subscribe_packet_and_sent_row() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.subscribe(subscribe("sensors/#", 1))).await;
    let subs = wait_packets(&fx, "SUBSCRIBE", 1).await;
    assert_eq!(subs[0].filters, [("sensors/#".to_owned(), 1)]);
    let n = subs[0].packet_id.expect("packet id");
    let sent = row(
        &mut live,
        is(MessageDir::Sent, MessageKind::Event, "SUBSCRIBE"),
    )
    .await;
    assert_eq!(sent.packet_id, Some(n));
    assert_eq!(
        json(&sent.preview),
        json(r#"[{"filter":"sensors/#","qos":1}]"#)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_suback_row_carries_the_granted_qos() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.subscribe(subscribe("sensors/#", 1))).await;
    let n = wait_packets(&fx, "SUBSCRIBE", 1).await[0].packet_id;
    let ack = row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "SUBACK"),
    )
    .await;
    assert_eq!(ack.packet_id, n);
    assert_eq!(json(&ack.preview), json("[1]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_retained_message_row() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.subscribe(subscribe("sensors/#", 1))).await;
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/temp")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(1));
    assert_eq!(m.retain, Some(true));
    assert_eq!(m.preview, "21.5");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_shared_subscription_receives_live_publishes() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.subscribe(subscribe("$share/g1/sensors/#", 1))).await;
    let ack = row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "SUBACK"),
    )
    .await;
    assert_eq!(json(&ack.preview), json("[1]"));
    fx.publish("sensors/hum", b"55", 0, false);
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/hum")).await;
    assert_eq!(m.preview, "55");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_refused_filter_is_named_and_the_session_stays_open() {
    let fx = broker(MqttOptions::default());
    let mut old = sensors_311(&fx.url());
    spec(&mut old).subscriptions.clear();
    let lab = lab(vec![bare(&fx.url()), old], None).await;
    for (tab, index, refusal) in [
        ("t", 0, r#"["not_authorized"]"#),
        ("u", 1, r#"["failure"]"#),
    ] {
        let mut live = lab.open(tab, index).await;
        live.opened().await;
        ok(live.handle.subscribe(subscribe("forbidden/#", 1))).await;
        let ack = row(
            &mut live,
            is(MessageDir::Received, MessageKind::Ack, "SUBACK"),
        )
        .await;
        assert_eq!(json(&ack.preview), json(refusal), "{tab}");
        ok(live.handle.subscribe(subscribe("sensors/#", 1))).await;
        row(&mut live, publish_row(MessageDir::Received, "sensors/temp")).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_unsubscribe_stops_delivery() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = subscribed(&fx).await;
    ok(live.handle.unsubscribe("sensors/#".into())).await;
    let unsubs = wait_packets(&fx, "UNSUBSCRIBE", 1).await;
    let filters: Vec<&str> = unsubs[0].filters.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(filters, ["sensors/#"]);
    let sent = row(
        &mut live,
        is(MessageDir::Sent, MessageKind::Event, "UNSUBSCRIBE"),
    )
    .await;
    let ack = row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "UNSUBACK"),
    )
    .await;
    assert!(ack.packet_id.is_some(), "{ack:?}");
    assert_eq!(ack.packet_id, sent.packet_id);
    fx.publish("sensors/hum", b"55", 0, false);
    let late = row_within(
        &mut live,
        Duration::from_millis(500),
        publish_row(MessageDir::Received, "sensors/hum"),
    )
    .await;
    assert!(late.is_none(), "{late:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_g_consecutive_subscribes_use_consecutive_ids() {
    let fx = broker(MqttOptions::default());
    let (_lab, live) = open_bare(&fx).await;
    ok(live.handle.subscribe(subscribe("a/#", 0))).await;
    ok(live.handle.subscribe(subscribe("b/#", 0))).await;
    let subs = wait_packets(&fx, "SUBSCRIBE", 2).await;
    let n = subs[0].packet_id.expect("packet id");
    assert_eq!(subs[1].packet_id, Some(n + 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_h_invalid_filters_never_reach_the_broker() {
    let fx = broker(MqttOptions::default());
    let (_lab, live) = open_bare(&fx).await;
    for filter in ["sensors/#/x", "", "sens+ors"] {
        let e = refused(live.handle.subscribe(subscribe(filter, 1)).await);
        assert_eq!(e.code(), "mqtt.filter_invalid", "{filter:?}");
        assert_eq!(e.args().get("filter").map(String::as_str), Some(filter));
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(packets(&fx, "SUBSCRIBE").is_empty(), "{:?}", fx.packets());
}

// ---------------------------------------------------------------- publish

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_qos0_publish_and_sent_row() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.publish(publish("sensors/led", "on", 0, false))).await;
    eventually("PUBLISH", || !publishes(&fx, "sensors/led").is_empty()).await;
    let p = &publishes(&fx, "sensors/led")[0];
    assert_eq!(p.qos, Some(0));
    assert_eq!(p.packet_id, None);
    let m = row(&mut live, publish_row(MessageDir::Sent, "sensors/led")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(0));
    assert_eq!(m.retain, Some(false));
    assert_eq!(m.packet_id, None);
    assert_eq!(m.preview, "on");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_qos1_gets_a_puback_row() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.publish(publish("sensors/led", "on", 1, false))).await;
    let ack = row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "PUBACK"),
    )
    .await;
    assert_eq!(ack.packet_id, Some(1));
    assert_eq!(ack.preview, "success");
    assert_eq!(publishes(&fx, "sensors/led")[0].packet_id, Some(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_qos2_full_exchange() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.publish(publish("sensors/led", "on", 1, false))).await;
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "PUBACK"),
    )
    .await;
    ok(live.handle.publish(publish("sensors/led", "on", 2, false))).await;
    for (dir, event) in [
        (MessageDir::Received, "PUBREC"),
        (MessageDir::Sent, "PUBREL"),
        (MessageDir::Received, "PUBCOMP"),
    ] {
        let m = row(&mut live, is(dir, MessageKind::Ack, event)).await;
        assert_eq!(m.packet_id, Some(2), "{event}");
    }
    assert_eq!(publishes(&fx, "sensors/led")[1].packet_id, Some(2));
    let rel = wait_packets(&fx, "PUBREL", 1).await;
    assert_eq!(rel[0].packet_id, Some(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_retained_publish_is_stored() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    ok(live.handle.publish(publish("sensors/led", "on", 1, true))).await;
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "PUBACK"),
    )
    .await;
    assert!(publishes(&fx, "sensors/led")[0].retain);
    assert_eq!(fx.retained("sensors/led"), Some(b"on".to_vec()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_json_text_as_is_and_binary_from_base64() {
    let fx = broker(MqttOptions::default());
    let (_lab, live) = open_bare(&fx).await;
    for (topic, format, payload) in [
        ("sensors/json", MessageFormat::Json, r#"{"a":1}"#),
        ("sensors/bin", MessageFormat::Binary, "AQID"),
    ] {
        let p = MqttPublish {
            topic: topic.into(),
            payload: OutgoingMessage {
                format,
                text: payload.into(),
            },
            qos: 0,
            retain: false,
        };
        ok(live.handle.publish(p)).await;
    }
    eventually("binary PUBLISH", || {
        !publishes(&fx, "sensors/bin").is_empty()
    })
    .await;
    assert_eq!(publishes(&fx, "sensors/json")[0].payload, br#"{"a":1}"#);
    assert_eq!(publishes(&fx, "sensors/bin")[0].payload, [1u8, 2, 3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_publish_returns_once_written_before_the_ack() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    let published = live.handle.publish(publish("sensors/slow", "x", 1, false));
    tokio::time::timeout(Duration::from_secs(1), ok(published))
        .await
        .expect("publish returned");
    eventually("PUBLISH", || !publishes(&fx, "sensors/slow").is_empty()).await;
    let ack = row_within(
        &mut live,
        Duration::from_millis(300),
        is(MessageDir::Received, MessageKind::Ack, "PUBACK"),
    )
    .await;
    assert!(ack.is_none(), "{ack:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_three_qos1_publishes_take_ids_1_2_3() {
    let fx = broker(MqttOptions::default());
    let (_lab, live) = open_bare(&fx).await;
    for _ in 0..3 {
        ok(live.handle.publish(publish("sensors/led", "on", 1, false))).await;
    }
    eventually("3 PUBLISH", || publishes(&fx, "sensors/led").len() == 3).await;
    let ids: Vec<_> = (publishes(&fx, "sensors/led").iter())
        .map(|p| p.packet_id)
        .collect();
    assert_eq!(ids, [Some(1), Some(2), Some(3)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_invalid_topic_or_qos_never_reach_the_broker() {
    let fx = broker(MqttOptions::default());
    let (_lab, live) = open_bare(&fx).await;
    for topic in ["sensors/#", "sensors/+", ""] {
        let e = refused(live.handle.publish(publish(topic, "x", 0, false)).await);
        assert_eq!(e.code(), "mqtt.topic_invalid", "{topic:?}");
        assert_eq!(e.args().get("topic").map(String::as_str), Some(topic));
    }
    let e = refused(
        live.handle
            .publish(publish("sensors/led", "x", 3, false))
            .await,
    );
    assert_eq!(e.code(), "mqtt.qos_invalid");
    assert_eq!(e.args().get("qos").map(String::as_str), Some("3"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(packets(&fx, "PUBLISH").is_empty(), "{:?}", fx.packets());
}

// ---------------------------------------------------------------- receive

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_qos1_publish_is_acked_with_its_id() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = subscribed(&fx).await;
    fx.publish("sensors/hum", b"55", 1, false);
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/hum")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(1));
    assert_eq!(m.preview, "55");
    let id = m.packet_id.expect("packet id");
    // The retained `sensors/temp` (QoS 1) delivered on subscribe is acked too.
    eventually("PUBACK of the publish", || {
        (packets(&fx, "PUBACK").iter()).any(|a| a.packet_id == Some(id))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_qos2_exchange_logs_one_publish() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = open_bare(&fx).await;
    // The broker delivers at most the granted QoS: subscribe with QoS 2.
    ok(live.handle.subscribe(subscribe("sensors/#", 2))).await;
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "SUBACK"),
    )
    .await;
    fx.publish("sensors/hum", b"55", 2, false);
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/hum")).await;
    let id = m.packet_id;
    assert!(id.is_some(), "{m:?}");
    assert_eq!(wait_packets(&fx, "PUBREC", 1).await[0].packet_id, id);
    assert_eq!(wait_packets(&fx, "PUBCOMP", 1).await[0].packet_id, id);
    live.drain(Duration::from_millis(300)).await;
    let received = (live.rows().iter())
        .filter(|m| publish_row(MessageDir::Received, "sensors/hum")(m))
        .count();
    assert_eq!(received, 1, "{:?}", live.rows());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_non_utf8_payload_is_a_binary_row() {
    let fx = broker(MqttOptions::default());
    let (lab, mut live) = subscribed(&fx).await;
    fx.publish("sensors/raw", &[0xff, 0xfe], 0, false);
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/raw")).await;
    assert_eq!(m.kind, MessageKind::Binary);
    let body = lab.fx.engine.session_message("t", m.seq).unwrap();
    assert_eq!(body.format, MessageFormat::Binary);
    assert_eq!(body.data, "//4=");
    assert!(!body.truncated);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_large_payload_is_cut_in_the_body_and_sized_on_the_wire() {
    let fx = broker(MqttOptions::default());
    let (lab, mut live) = subscribed(&fx).await;
    let payload = vec![b'a'; 3 * 1024 * 1024];
    fx.publish("sensors/big", &payload, 0, false);
    let m = row(&mut live, publish_row(MessageDir::Received, "sensors/big")).await;
    // v5 PUBLISH QoS 0: type byte, 4-byte remaining length, topic length + 11-byte
    // topic, empty property block, payload.
    assert_eq!(m.size, payload.len() as u64 + 1 + 4 + 2 + 11 + 1);
    let body = lab.fx.engine.session_message("t", m.seq).unwrap();
    assert!(body.truncated);
    assert!(body.data.len() <= 2 * 1024 * 1024, "{}", body.data.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_topic_alias_resolves_to_its_topic() {
    let fx = broker(MqttOptions {
        alias: true,
        ..MqttOptions::default()
    });
    let (_lab, mut live) = subscribed(&fx).await;
    fx.publish("sensors/hum", b"1", 0, false);
    let first = publish_row(MessageDir::Received, "sensors/hum");
    row(&mut live, |m| first(m) && m.preview == "1").await;
    fx.publish("sensors/hum", b"2", 0, false);
    let m = row(&mut live, |m| {
        m.event.as_deref() == Some("PUBLISH") && m.preview == "2"
    })
    .await;
    assert_eq!(m.topic.as_deref(), Some("sensors/hum"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_unknown_alias_closes_with_packet_invalid() {
    let fx = broker(MqttOptions::default());
    let (_lab, mut live) = subscribed(&fx).await;
    // PUBLISH v5, QoS 0, empty topic, properties: topic alias 9, payload "x".
    fx.send_raw(&[0x30, 0x07, 0x00, 0x00, 0x03, 0x23, 0x00, 0x09, b'x']);
    assert_eq!(closed_by_error(&mut live).await, "mqtt.packet_invalid");
}
