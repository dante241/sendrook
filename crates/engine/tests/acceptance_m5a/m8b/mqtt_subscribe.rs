//! AC-10.a–h: `SessionHandle::subscribe` / `unsubscribe` and their log rows.

use std::time::Duration;

use sendrook_model::{MessageDir, MessageKind};

use super::support::*;

fn suback() -> impl Fn(&sendrook_model::SessionMessage) -> bool {
    row(MessageDir::Received, MessageKind::Ack, "SUBACK")
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_subscribe_packet_and_sent_row() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .subscribe(subscribe("sensors/#", 1))
        .await
        .unwrap();
    let subs = fx.wait_packets("SUBSCRIBE", 1).await;
    assert_eq!(subs[0].filters, [("sensors/#".to_string(), 1)]);
    let n = subs[0].packet_id.expect("packet id");
    let sent = live
        .message(row(MessageDir::Sent, MessageKind::Event, "SUBSCRIBE"))
        .await;
    assert_eq!(sent.packet_id, Some(n));
    assert_eq!(
        json(&sent.preview),
        json(r#"[{"filter":"sensors/#","qos":1}]"#)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_suback_row() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .subscribe(subscribe("sensors/#", 1))
        .await
        .unwrap();
    let n = fx.wait_packets("SUBSCRIBE", 1).await[0].packet_id;
    let ack = live.message(suback()).await;
    assert_eq!(ack.packet_id, n);
    assert_eq!(json(&ack.preview), json("[1]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_retained_message_row() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .subscribe(subscribe("sensors/#", 1))
        .await
        .unwrap();
    let m = live.message(got_publish("sensors/temp")).await;
    assert_eq!(m.kind, MessageKind::Text);
    assert_eq!(m.qos, Some(1));
    assert_eq!(m.retain, Some(true));
    assert_eq!(m.preview, "21.5");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_shared_subscription_receives_live_publishes() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .subscribe(subscribe("$share/g1/sensors/#", 1))
        .await
        .unwrap();
    let ack = live.message(suback()).await;
    assert_eq!(json(&ack.preview), json("[1]"));
    fx.mqtt.publish("sensors/hum", b"55", 0, false);
    let m = live.message(got_publish("sensors/hum")).await;
    assert_eq!(m.preview, "55");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_forbidden_filter_fails_session_stays_open() {
    let fx = fx().await;
    let mut live = fx.open_bare("t").await;
    live.handle
        .subscribe(subscribe("forbidden/#", 1))
        .await
        .unwrap();
    let ack = live.message(suback()).await;
    assert_eq!(json(&ack.preview), json(r#"["not_authorized"]"#));
    live.handle
        .subscribe(subscribe("sensors/#", 1))
        .await
        .unwrap();
    live.message(got_publish("sensors/temp")).await;

    fx.mqtt_spec(fx.ids.sensors_311, |s| s.subscriptions.clear())
        .await;
    let (mut old, _) = fx.open("u", fx.ids.sensors_311).await;
    old.handle
        .subscribe(subscribe("forbidden/#", 1))
        .await
        .unwrap();
    let ack = old.message(suback()).await;
    assert_eq!(json(&ack.preview), json(r#"["failure"]"#));
    old.handle
        .subscribe(subscribe("sensors/#", 1))
        .await
        .unwrap();
    old.message(got_publish("sensors/temp")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_unsubscribe_stops_delivery() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    live.message(suback()).await;
    live.handle.unsubscribe("sensors/#".into()).await.unwrap();
    let unsubs = fx.wait_packets("UNSUBSCRIBE", 1).await;
    assert_eq!(
        unsubs[0]
            .filters
            .iter()
            .map(|f| f.0.as_str())
            .collect::<Vec<_>>(),
        ["sensors/#"]
    );
    let sent = live
        .message(row(MessageDir::Sent, MessageKind::Event, "UNSUBSCRIBE"))
        .await;
    let ack = live
        .message(row(MessageDir::Received, MessageKind::Ack, "UNSUBACK"))
        .await;
    assert!(ack.packet_id.is_some());
    assert_eq!(ack.packet_id, sent.packet_id);
    fx.mqtt.publish("sensors/hum", b"55", 0, false);
    let late = live
        .message_within(Duration::from_millis(500), got_publish("sensors/hum"))
        .await;
    assert!(late.is_none(), "{late:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_g_consecutive_subscribes_use_consecutive_ids() {
    let fx = fx().await;
    let live = fx.open_bare("t").await;
    live.handle.subscribe(subscribe("a/#", 0)).await.unwrap();
    live.handle.subscribe(subscribe("b/#", 0)).await.unwrap();
    let subs = fx.wait_packets("SUBSCRIBE", 2).await;
    let n = subs[0].packet_id.unwrap();
    assert_eq!(subs[1].packet_id, Some(n + 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_h_invalid_filters_never_reach_the_broker() {
    let fx = fx().await;
    let live = fx.open_bare("t").await;
    for filter in ["sensors/#/x", "", "sens+ors"] {
        let (code, args) = err_of(live.handle.subscribe(subscribe(filter, 1)).await);
        assert_eq!(code, "mqtt.filter_invalid", "{filter:?}");
        assert_eq!(arg(&args, "filter"), Some(filter));
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fx.packets("SUBSCRIBE").is_empty());
}
