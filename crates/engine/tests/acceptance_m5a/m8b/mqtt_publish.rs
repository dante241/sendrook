//! AC-11.a–h: `SessionHandle::publish` with QoS 0/1/2, retain, payload formats, and
//! checks before the network.

use std::time::Duration;

use sendrook_model::{MessageDir, MessageFormat, MessageKind, MqttPublish, OutgoingMessage};

use super::support::*;

fn sent_publish(topic: &str) -> impl Fn(&sendrook_model::SessionMessage) -> bool {
    let topic = topic.to_string();
    move |m| {
        m.dir == MessageDir::Sent
            && m.event.as_deref() == Some("PUBLISH")
            && m.topic.as_deref() == Some(topic.as_str())
    }
}

fn publishes(fx: &Fx, topic: &str) -> Vec<sendrook_engine::fixture::mqtt::MqttRecord> {
    fx.packets("PUBLISH")
        .into_iter()
        .filter(|p| p.topic.as_deref() == Some(topic))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_qos0_publish_and_row() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .publish(publish("sensors/led", "on", 0, false))
        .await
        .unwrap();
    eventually(|| !publishes(&fx, "sensors/led").is_empty(), "PUBLISH").await;
    let p = &publishes(&fx, "sensors/led")[0];
    assert_eq!(p.qos, Some(0));
    assert_eq!(p.packet_id, None);
    let m = live.message(sent_publish("sensors/led")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(0));
    assert_eq!(m.retain, Some(false));
    assert_eq!(m.packet_id, None);
    assert_eq!(m.preview, "on");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_qos1_gets_puback_row() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .publish(publish("sensors/led", "on", 1, false))
        .await
        .unwrap();
    let ack = live
        .message(row(MessageDir::Received, MessageKind::Ack, "PUBACK"))
        .await;
    assert_eq!(ack.packet_id, Some(1));
    assert_eq!(ack.preview, "success");
    assert_eq!(publishes(&fx, "sensors/led")[0].packet_id, Some(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_qos2_full_exchange() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .publish(publish("sensors/led", "on", 1, false))
        .await
        .unwrap();
    live.message(row(MessageDir::Received, MessageKind::Ack, "PUBACK"))
        .await;
    live.handle
        .publish(publish("sensors/led", "on", 2, false))
        .await
        .unwrap();
    for (dir, event) in [
        (MessageDir::Received, "PUBREC"),
        (MessageDir::Sent, "PUBREL"),
        (MessageDir::Received, "PUBCOMP"),
    ] {
        let m = live.message(row(dir, MessageKind::Ack, event)).await;
        assert_eq!(m.packet_id, Some(2), "{event}");
    }
    assert_eq!(publishes(&fx, "sensors/led")[1].packet_id, Some(2));
    let rel = fx.wait_packets("PUBREL", 1).await;
    assert_eq!(rel[0].packet_id, Some(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_retained_publish_is_stored() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .publish(publish("sensors/led", "on", 1, true))
        .await
        .unwrap();
    live.message(row(MessageDir::Received, MessageKind::Ack, "PUBACK"))
        .await;
    assert!(publishes(&fx, "sensors/led")[0].retain);
    assert_eq!(fx.mqtt.retained("sensors/led"), Some(b"on".to_vec()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_json_and_binary_payloads() {
    let fx = fx().await;
    let live = fx.open_bare("t").await;
    for (topic, format, text) in [
        ("sensors/json", MessageFormat::Json, r#"{"a":1}"#),
        ("sensors/bin", MessageFormat::Binary, "AQID"),
    ] {
        live.handle
            .publish(MqttPublish {
                topic: topic.into(),
                payload: OutgoingMessage {
                    format,
                    text: text.into(),
                },
                qos: 0,
                retain: false,
            })
            .await
            .unwrap();
    }
    eventually(
        || !publishes(&fx, "sensors/bin").is_empty(),
        "binary PUBLISH",
    )
    .await;
    assert_eq!(publishes(&fx, "sensors/json")[0].payload, br#"{"a":1}"#);
    assert_eq!(publishes(&fx, "sensors/bin")[0].payload, [1u8, 2, 3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_publish_returns_before_the_ack() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    tokio::time::timeout(
        Duration::from_secs(1),
        live.handle.publish(publish("sensors/slow", "x", 1, false)),
    )
    .await
    .expect("publish returned")
    .unwrap();
    eventually(|| !publishes(&fx, "sensors/slow").is_empty(), "PUBLISH").await;
    let ack = live
        .message_within(
            Duration::from_millis(300),
            row(MessageDir::Received, MessageKind::Ack, "PUBACK"),
        )
        .await;
    assert!(ack.is_none(), "{ack:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_three_qos1_publishes_take_ids_1_2_3() {
    let fx = fx().await;
    let live = fx.open_bare("t").await;
    for _ in 0..3 {
        live.handle
            .publish(publish("sensors/led", "on", 1, false))
            .await
            .unwrap();
    }
    eventually(|| publishes(&fx, "sensors/led").len() == 3, "3 PUBLISH").await;
    let ids: Vec<_> = publishes(&fx, "sensors/led")
        .iter()
        .map(|p| p.packet_id)
        .collect();
    assert_eq!(ids, [Some(1), Some(2), Some(3)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_invalid_topic_or_qos_never_reach_the_broker() {
    let fx = fx().await;
    let live = fx.open_bare("t").await;
    for topic in ["sensors/#", "sensors/+", ""] {
        let (code, args) = err_of(live.handle.publish(publish(topic, "x", 0, false)).await);
        assert_eq!(code, "mqtt.topic_invalid", "{topic:?}");
        assert_eq!(arg(&args, "topic"), Some(topic));
    }
    let (code, args) = err_of(
        live.handle
            .publish(publish("sensors/led", "x", 3, false))
            .await,
    );
    assert_eq!(code, "mqtt.qos_invalid");
    assert_eq!(arg(&args, "qos"), Some("3"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.packets("PUBLISH").is_empty());
}
