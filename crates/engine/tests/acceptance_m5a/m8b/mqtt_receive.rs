//! AC-12.a–e, g: PUBLISH from the broker: QoS 1/2 acks, binary and large payloads, topic
//! aliases. (AC-12.f is a codec vector test: the codec is not public.)

use std::time::Duration;

use sendrook_engine::fixture::mqtt::MqttOptions;
use sendrook_model::{MessageDir, MessageFormat, MessageKind};

use super::support::*;

/// `Sensors` open with its `sensors/#` subscription acknowledged.
async fn subscribed(fx: &Fx) -> Live {
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    live.message(row(MessageDir::Received, MessageKind::Ack, "SUBACK"))
        .await;
    live
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_qos1_publish_is_acked_with_its_id() {
    let fx = fx().await;
    let mut live = subscribed(&fx).await;
    fx.mqtt.publish("sensors/hum", b"55", 1, false);
    let m = live.message(got_publish("sensors/hum")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(1));
    assert_eq!(m.preview, "55");
    let id = m.packet_id.expect("packet id");
    // The retained `sensors/temp` (QoS 1) is acked too: look for this publish's id.
    eventually(
        || fx.packets("PUBACK").iter().any(|a| a.packet_id == Some(id)),
        "PUBACK of sensors/hum",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_qos2_exchange_logs_one_publish() {
    // Delivery QoS is the granted one: subscribe `sensors/#` at QoS 2.
    let fx = fx_with(|ws, ids| {
        req_mut(ws, ids.sensors)
            .mqtt
            .as_mut()
            .unwrap()
            .subscriptions[0]
            .qos = 2;
    })
    .await;
    let mut live = subscribed(&fx).await;
    fx.mqtt.publish("sensors/hum", b"55", 2, false);
    let m = live.message(got_publish("sensors/hum")).await;
    let id = m.packet_id;
    assert_eq!(fx.wait_packets("PUBREC", 1).await[0].packet_id, id);
    assert_eq!(fx.wait_packets("PUBCOMP", 1).await[0].packet_id, id);
    live.drain_for(Duration::from_millis(300)).await;
    let n = live
        .messages()
        .iter()
        .filter(|m| got_publish("sensors/hum")(m))
        .count();
    assert_eq!(n, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_non_utf8_payload_is_binary() {
    let fx = fx().await;
    let mut live = subscribed(&fx).await;
    fx.mqtt.publish("sensors/raw", &[0xff, 0xfe], 0, false);
    let m = live.message(got_publish("sensors/raw")).await;
    assert_eq!(m.kind, MessageKind::Binary);
    let body = fx.engine.session_message("t", m.seq).unwrap();
    assert_eq!(body.format, MessageFormat::Binary);
    assert_eq!(body.data, "//4=");
    assert!(!body.truncated);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_large_payload_is_truncated_in_the_body() {
    let fx = fx().await;
    let mut live = subscribed(&fx).await;
    let payload = vec![b'a'; 3 * 1024 * 1024];
    fx.mqtt.publish("sensors/big", &payload, 0, false);
    let m = live.message(got_publish("sensors/big")).await;
    assert!(m.size >= payload.len() as u64, "{}", m.size);
    let body = fx.engine.session_message("t", m.seq).unwrap();
    assert!(body.truncated);
    assert!(body.data.len() <= 2 * 1024 * 1024, "{}", body.data.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_topic_alias_resolved() {
    let fx = with_broker(MqttOptions {
        alias: true,
        ..MqttOptions::default()
    })
    .await;
    let mut live = subscribed(&fx).await;
    fx.mqtt.publish("sensors/hum", b"1", 0, false);
    live.message(|m| got_publish("sensors/hum")(m) && m.preview == "1")
        .await;
    fx.mqtt.publish("sensors/hum", b"2", 0, false);
    let m = live
        .message(|m| m.event.as_deref() == Some("PUBLISH") && m.preview == "2")
        .await;
    assert_eq!(m.topic.as_deref(), Some("sensors/hum"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_unknown_alias_closes_with_packet_invalid() {
    let fx = fx().await;
    let mut live = subscribed(&fx).await;
    // PUBLISH v5, QoS 0, empty topic, properties: topic alias 9, payload "x".
    fx.mqtt
        .send_raw(&[0x30, 0x07, 0x00, 0x00, 0x03, 0x23, 0x00, 0x09, b'x']);
    let (code, _) = live.closed_by_error().await;
    assert_eq!(code, "mqtt.packet_invalid");
}
