//! AC-15.a–f: one history entry per dialect session, secrets masked, verbatim frames.

use std::time::Duration;

use sendrook_model::{HistorySummary, MessageDir, MessageKind, RequestEdit};
use serde_json::{Value, json};

use super::support::*;

/// `SIO Notifications`: emit `join` with ack, see the ack and `notify`, close.
async fn sio_session(fx: &Dialects) -> Live {
    let (mut live, _) = fx.open("s", fx.ids.sio).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, true))
        .await
        .unwrap();
    live.message(is(MessageDir::Received, MessageKind::Ack))
        .await;
    live.message(row(MessageDir::Received, MessageKind::Event, "notify"))
        .await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    live
}

/// `Prices`: three `next`, close.
async fn prices_session(fx: &Dialects) -> Live {
    let (mut live, _) = fx.open("g", fx.ids.prices).await;
    for _ in 0..3 {
        live.message(row(MessageDir::Received, MessageKind::Data, "next"))
            .await;
    }
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    live
}

async fn one_entry(fx: &Dialects, before: usize) -> HistorySummary {
    let entries = fx.new_entries(before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.history_count().await, before + 1);
    entries.into_iter().next().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_sio_session_one_entry_with_masked_url() {
    let fx = dialects().await;
    let before = fx.history_count().await;
    sio_session(&fx).await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    assert_eq!(
        entry.sent.unwrap().url,
        format!(
            "ws://127.0.0.1:{}/socket.io/?token=***&EIO=4&transport=websocket",
            fx.sio.addr.port()
        )
    );
    assert_eq!(
        fx.sio.handshakes()[0].path_and_query,
        "/socket.io/?token=1&EIO=4&transport=websocket"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_jsonl_rows_carry_event_ack_id_op_id() {
    let fx = dialects().await;
    let before = fx.history_count().await;
    sio_session(&fx).await;
    let e = one_entry(&fx, before).await;
    let sio = rows(&fx.body_lines(e.id).await);
    assert!(
        sio.iter()
            .any(|r| r["event"] == json!("join") && r["ack_id"] == json!(1)),
        "{sio:?}"
    );
    assert!(sio.iter().any(|r| r["event"] == json!("notify")), "{sio:?}");

    let before = fx.history_count().await;
    prices_session(&fx).await;
    let e = one_entry(&fx, before).await;
    let gql = rows(&fx.body_lines(e.id).await);
    assert!(gql.iter().any(|r| r["op_id"] == json!("1")), "{gql:?}");
}

/// The JSON `text` of the first row whose text satisfies `pred`.
fn text_row(rows: &[Value], pred: impl Fn(&str) -> bool) -> String {
    rows.iter()
        .filter_map(|r| r["text"].as_str())
        .find(|t| pred(t))
        .unwrap_or_else(|| panic!("no such row: {rows:?}"))
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_secret_never_stored() {
    let fx = dialects().await;
    let before = fx.history_count().await;
    sio_session(&fx).await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let lines = fx.body_lines(e.id).await;
    assert!(!format!("{entry:?}").contains(API_KEY));
    assert!(!lines.join("\n").contains(API_KEY), "{lines:?}");
    let connect = text_row(&rows(&lines), |t| t.starts_with("40/admin,"));
    assert_eq!(connect, r#"40/admin,{"token":"***"}"#);

    let before = fx.history_count().await;
    prices_session(&fx).await;
    let e = one_entry(&fx, before).await;
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let lines = fx.body_lines(e.id).await;
    assert!(!format!("{entry:?}").contains(API_KEY));
    assert!(!lines.join("\n").contains(API_KEY), "{lines:?}");
    // AC-15.c (amended): the whole value is masked, one rule for every kind.
    assert_eq!(
        sent_values(entry.sent.as_ref().unwrap(), "authorization"),
        ["***"]
    );
    let init = text_row(&rows(&lines), |t| t.contains("connection_init"));
    assert_eq!(json(&init)["payload"], json!({"token": "***"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_session_message_returns_verbatim_frames() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("s", fx.ids.sio).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, false))
        .await
        .unwrap();
    let notify = live
        .message(row(MessageDir::Received, MessageKind::Event, "notify"))
        .await;
    assert_eq!(
        fx.engine.session_message("s", notify.seq).unwrap().data,
        r#"42/admin,["notify",{"room":"ops","n":1}]"#
    );

    let (mut live, _) = fx.open("g", fx.ids.prices).await;
    let next = live
        .message(row(MessageDir::Received, MessageKind::Data, "next"))
        .await;
    let data = fx.engine.session_message("g", next.seq).unwrap().data;
    assert_eq!(
        json(&data),
        json!({"id": "1", "type": "next", "payload": {"data": {"price": {"value": 101, "at": "t1"}}}})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_one_console_entry_per_connect() {
    let fx = dialects().await;
    let before = fx.console().len();
    let (mut live, _) = fx.open("s", fx.ids.sio).await;
    fx.sio.kill();
    live.reconnecting().await;
    fx.sio.restart();
    live.opened().await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    eventually(|| fx.console().len() >= before + 2, "two console entries").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fx.console().len(), before + 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_session_failing_before_open_has_an_entry() {
    let fx = dialects().await;
    fx.edit(
        fx.ids.sio_root,
        RequestEdit::Url("{{sioUrl}}/private".into()),
    )
    .await;
    let before = fx.history_count().await;
    let mut live = fx.live("p", fx.ids.sio_root).await;
    live.closed_by_error().await;
    one_entry(&fx, before).await;
}
