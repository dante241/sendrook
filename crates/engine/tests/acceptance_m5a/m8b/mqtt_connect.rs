//! AC-07.a–m, AC-08.a–f: CONNECT / CONNACK of `Sensors`, refusals, and the fall-back
//! from MQTT 5 to 3.1.1.

use std::time::Duration;

use sendrook_engine::fixture::mqtt::MqttOptions;
use sendrook_model::{Auth, MessageDir, MessageKind, MqttVersion, RequestEdit};

use super::support::*;

fn connack(live: &Live) -> Option<sendrook_model::SessionMessage> {
    live.messages()
        .into_iter()
        .find(|m| m.dir == MessageDir::Received && m.event.as_deref() == Some("CONNACK"))
}

fn versions(fx: &Fx) -> Vec<u8> {
    fx.packets("CONNECT").iter().map(|p| p.version).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_connect_carries_the_interpolated_spec_and_auth() {
    let fx = fx().await;
    let _ = fx.open("t", fx.ids.sensors).await;
    let connects = fx.packets("CONNECT");
    assert_eq!(connects.len(), 1, "{connects:?}");
    let c = &connects[0];
    assert_eq!(c.version, 5);
    assert_eq!(c.client_id.as_deref(), Some(DEVICE));
    assert_eq!(c.clean, Some(true));
    assert_eq!(c.keep_alive, Some(60));
    assert_eq!(c.username.as_deref(), Some("sensor"));
    assert_eq!(c.password.as_deref(), Some(BROKER_PASS));
    assert_eq!(
        c.will,
        Some((
            "devices/sendrook-1/status".to_string(),
            b"offline".to_vec(),
            1,
            true
        ))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_one_open_and_connack_row() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    let row = live
        .message(row(MessageDir::Received, MessageKind::Open, "CONNACK"))
        .await;
    assert_eq!(
        json(&row.preview)["session_present"],
        false,
        "{}",
        row.preview
    );
    live.drain_for(Duration::from_millis(300)).await;
    assert_eq!(live.open_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_connect_row_masks_the_password() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    let row = live
        .message(row(MessageDir::Sent, MessageKind::Event, "CONNECT"))
        .await;
    let v = json(&row.preview);
    assert_eq!(v["client_id"], "sendrook-1", "{v}");
    assert_eq!(v["username"], "sensor", "{v}");
    assert_eq!(v["password"], "***", "{v}");
    assert!(!row.preview.contains(BROKER_PASS));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_handshake_of_a_tcp_session() {
    let fx = fx().await;
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    assert_eq!(hs.status, 0);
    assert_eq!(hs.subprotocol.as_deref(), Some("mqtt/5"));
    assert_eq!(hs.sent.method, "CONNECT");
    assert_eq!(
        hs.sent.url,
        format!("mqtt://127.0.0.1:{}", fx.mqtt.addr.port())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_spec_subscription_sent_after_open() {
    let fx = fx().await;
    let _ = fx.open("t", fx.ids.sensors).await;
    let subs = fx.wait_packets("SUBSCRIBE", 1).await;
    assert_eq!(subs[0].filters, [("sensors/#".to_string(), 1)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_empty_client_id_gets_one_assigned() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| s.client_id.clear()).await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    assert_eq!(fx.packets("CONNECT")[0].client_id.as_deref(), Some(""));
    let row = live
        .message(row(MessageDir::Received, MessageKind::Open, "CONNACK"))
        .await;
    assert!(
        row.preview.contains(r#""assigned_client_id":"auto-1""#),
        "{}",
        row.preview
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_bad_user_is_connect_refused() {
    let fx = fx().await;
    fx.edit(fx.ids.sensors, RequestEdit::Auth(basic("bad", "x")))
        .await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sensors).await);
    assert_eq!(code, "mqtt.connect_refused");
    assert_eq!(arg(&args, "code"), Some("134"));
    assert_eq!(arg(&args, "reason"), Some("bad_user_name_or_password"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_missing_connack_times_out() {
    let fx = with_broker(MqttOptions {
        no_connack: true,
        ..MqttOptions::default()
    })
    .await;
    fx.settings(fx.ids.sensors, |s| s.timeout_ms = Some(300))
        .await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sensors).await);
    assert_eq!(code, "mqtt.connack_timeout");
    assert_eq!(arg(&args, "ms"), Some("300"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_bearer_auth_is_unsupported_with_a_warning() {
    let fx = fx().await;
    fx.edit(
        fx.ids.sensors,
        RequestEdit::Auth(crate::support::bearer("tk")),
    )
    .await;
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    let w = with_code(&hs.warnings, "mqtt.auth_unsupported");
    assert_eq!(w.len(), 1, "{:?}", hs.warnings);
    assert_eq!(w[0].args.get("auth").map(String::as_str), Some("bearer"));
    let c = &fx.packets("CONNECT")[0];
    assert_eq!(c.username, None);
    assert_eq!(c.password, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_j_userinfo_becomes_the_login() {
    let fx = fx().await;
    let port = fx.mqtt.addr.port();
    fx.edit(fx.ids.sensors, RequestEdit::Auth(Auth::None)).await;
    fx.edit(
        fx.ids.sensors,
        RequestEdit::Url(format!("mqtt://u1:pw1@127.0.0.1:{port}")),
    )
    .await;
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    let c = &fx.packets("CONNECT")[0];
    assert_eq!(c.username.as_deref(), Some("u1"));
    assert_eq!(c.password.as_deref(), Some("pw1"));
    assert_eq!(hs.sent.url, format!("mqtt://127.0.0.1:{port}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_k_v311_without_client_id_and_clean_start_off() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors_311, |s| {
        s.client_id.clear();
        s.clean_start = Some(false);
    })
    .await;
    let (code, _) = err_of(open_live(&fx.engine, "t", fx.ids.sensors_311).await);
    assert_eq!(code, "mqtt.client_id_required");
    assert!(fx.mqtt.packets().is_empty(), "{:?}", fx.mqtt.packets());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_l_wildcard_will_topic_is_invalid() {
    let fx = fx().await;
    fx.mqtt_spec(fx.ids.sensors, |s| {
        s.will.as_mut().unwrap().topic = "bad/#".into()
    })
    .await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sensors).await);
    assert_eq!(code, "mqtt.topic_invalid");
    assert_eq!(arg(&args, "topic"), Some("bad/#"));
    assert!(fx.mqtt.packets().is_empty(), "{:?}", fx.mqtt.packets());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_m_post_response_script_skipped() {
    let fx = fx().await;
    fx.edit(
        fx.ids.sensors,
        RequestEdit::Scripts(crate::support::post(r#"pm.environment.set("ran", "yes");"#)),
    )
    .await;
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    assert!(
        codes(&hs.warnings).contains(&"session.post_skipped".to_string()),
        "{:?}",
        hs.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_v311_only_broker_gets_two_connects_and_one_open() {
    let fx = with_broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    })
    .await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    assert_eq!(versions(&fx), [5, 4]);
    live.drain_for(Duration::from_millis(300)).await;
    assert_eq!(live.open_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_fallback_row_connack_and_subprotocol() {
    let fx = with_broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    })
    .await;
    let (mut live, hs) = fx.open("t", fx.ids.sensors).await;
    assert_eq!(hs.subprotocol.as_deref(), Some("mqtt/3.1.1"));
    let info = live
        .message(row(
            MessageDir::Info,
            MessageKind::Text,
            "mqtt.version_fallback",
        ))
        .await;
    assert_eq!(info.preview, "3.1.1");
    live.message(row(MessageDir::Received, MessageKind::Open, "CONNACK"))
        .await;
    let ack = connack(&live).unwrap();
    assert_eq!(json(&ack.preview)["version"], "3.1.1", "{}", ack.preview);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_unsupported_v5_falls_back_the_same_way() {
    let fx = with_broker(MqttOptions {
        unsupported_v5: true,
        ..MqttOptions::default()
    })
    .await;
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    assert_eq!(versions(&fx), [5, 4]);
    assert_eq!(hs.subprotocol.as_deref(), Some("mqtt/3.1.1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_sensors_311_sends_one_v4_connect() {
    let fx = fx().await;
    let (_live, _) = fx.open("t", fx.ids.sensors_311).await;
    assert_eq!(versions(&fx), [4]);
    assert_eq!(
        fx.request(fx.ids.sensors_311).await.mqtt.unwrap().version,
        MqttVersion::V311
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_fallen_back_session_reconnects_with_v4() {
    let fx = with_broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    })
    .await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.mqtt.kill();
    live.reconnecting().await;
    fx.mqtt.restart();
    live.opened().await;
    assert_eq!(versions(&fx), [5, 4, 4]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_refusal_after_fallback() {
    let fx = with_broker(MqttOptions {
        v311_only: true,
        ..MqttOptions::default()
    })
    .await;
    fx.edit(fx.ids.sensors, RequestEdit::Auth(basic("bad", "x")))
        .await;
    let (code, args) = err_of(open_live(&fx.engine, "t", fx.ids.sensors).await);
    assert_eq!(code, "mqtt.connect_refused");
    assert_eq!(arg(&args, "code"), Some("4"));
    assert_eq!(arg(&args, "reason"), Some("bad_user_name_or_password"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(versions(&fx), [5, 4]);
}
