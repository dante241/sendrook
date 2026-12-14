//! AC-14.a–g: one history entry per MQTT session, rows with the MQTT fields, the broker
//! password never stored.

use std::time::Duration;

use sendrook_model::{Auth, HistorySummary, MessageDir, MessageKind, RequestEdit};
use serde_json::Value;

use super::support::*;

/// `Sensors`: subscription acked, retained row seen, publish QoS 1 acked, close.
async fn session(fx: &Fx) -> Live {
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    live.message(got_publish("sensors/temp")).await;
    live.handle
        .publish(publish("sensors/led", "on", 1, false))
        .await
        .unwrap();
    live.message(row(MessageDir::Received, MessageKind::Ack, "PUBACK"))
        .await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    live
}

async fn one_entry(fx: &Fx, before: usize) -> HistorySummary {
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.history_count().await, before + 1);
    entries.into_iter().next().unwrap()
}

/// The JSON summary of the CONNECT row of `rows`.
fn connect_row(rows: &[Value]) -> Value {
    let r = rows
        .iter()
        .find(|r| r["event"] == "CONNECT")
        .unwrap_or_else(|| panic!("no CONNECT row: {rows:?}"));
    json(r["text"].as_str().unwrap_or_else(|| panic!("no text: {r}")))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_one_entry_with_the_origin_url() {
    let fx = fx().await;
    let before = fx.history_count().await;
    session(&fx).await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    assert_eq!(
        entry.sent.unwrap().url,
        format!("mqtt://127.0.0.1:{}", fx.mqtt.addr.port())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_jsonl_rows_carry_the_mqtt_fields() {
    let fx = fx().await;
    let before = fx.history_count().await;
    session(&fx).await;
    let e = one_entry(&fx, before).await;
    let rows = rows(&fx.body_lines(e.id).await);
    assert!(
        rows.iter()
            .any(|r| r["topic"] == "sensors/temp" && r["qos"] == 1 && r["retain"] == true),
        "{rows:?}"
    );
    assert!(rows.iter().any(|r| r["packet_id"] == 1), "{rows:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_password_masked_and_never_stored() {
    let fx = fx().await;
    let before = fx.history_count().await;
    let console_before = fx.console().len();
    session(&fx).await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let lines = fx.body_lines(e.id).await;
    assert_eq!(connect_row(&rows(&lines))["password"], "***");
    assert!(!format!("{entry:?}").contains(BROKER_PASS));
    assert!(!lines.join("\n").contains(BROKER_PASS), "{lines:?}");
    let console = fx.console();
    assert!(console.len() > console_before);
    for c in &console[..] {
        assert!(!format!("{c:?}").contains(BROKER_PASS), "{c:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_connect_body_is_the_summary() {
    let fx = fx().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    let c = live
        .message(row(MessageDir::Sent, MessageKind::Event, "CONNECT"))
        .await;
    let body = fx.engine.session_message("t", c.seq).unwrap();
    let v = json(&body.data);
    assert_eq!(v["password"], "***", "{v}");
    assert_eq!(v["client_id"], DEVICE, "{v}");
    assert!(!body.data.contains(BROKER_PASS));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_one_console_entry_per_connect() {
    let fx = fx().await;
    let before = fx.console().len();
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    fx.mqtt.kill();
    live.reconnecting().await;
    fx.mqtt.restart();
    live.opened().await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    eventually(|| fx.console().len() >= before + 2, "two console entries").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.console().len(), before + 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_userinfo_password_never_stored() {
    let fx = fx().await;
    let port = fx.mqtt.addr.port();
    fx.edit(fx.ids.sensors, RequestEdit::Auth(Auth::None)).await;
    fx.edit(
        fx.ids.sensors,
        RequestEdit::Url(format!("mqtt://u1:pw1@127.0.0.1:{port}")),
    )
    .await;
    let before = fx.history_count().await;
    let (mut live, _) = fx.open("t", fx.ids.sensors).await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    assert_eq!(
        entry.sent.as_ref().unwrap().url,
        format!("mqtt://127.0.0.1:{port}")
    );
    let lines = fx.body_lines(e.id).await;
    assert!(!format!("{entry:?}").contains("pw1"));
    assert!(!lines.join("\n").contains("pw1"), "{lines:?}");
    for c in fx.console() {
        assert!(!format!("{c:?}").contains("pw1"), "{c:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_refused_session_has_an_entry() {
    let fx = fx().await;
    fx.edit(fx.ids.sensors, RequestEdit::Auth(basic("bad", "x")))
        .await;
    let before = fx.history_count().await;
    let _ = fx.failure("t", fx.ids.sensors).await;
    one_entry(&fx, before).await;
}
