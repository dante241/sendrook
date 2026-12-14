//! History of MQTT sessions: one entry per session, its body the message log as JSONL
//! with the MQTT fields of each row, and the broker password nowhere in the history or
//! the console.
//!
//! The broker is `fixture::mqtt`: its retained store holds `sensors/temp` = `21.5`
//! (QoS 1), username `bad` is refused, `kill()` / `restart()` drop and bring back every
//! connection. Lab, sessions and polling come from the shared helpers in `mqtt_connect`;
//! the environment holds the secret `brokerPass` = `s3cret-9f`. The engine logs nothing
//! through `tracing`, so only the history and the console are checked.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::mqtt::{MqttFixture, MqttOptions};
use sendrook_model::{
    Auth, CloseBy, HistoryQuery, HistorySummary, Id, MessageDir, MessageFormat, MessageKind,
    MqttPublish, OutgoingMessage, SessionEvent, SessionMessage, TextMode,
};
use serde_json::Value;

use crate::mqtt_connect::{Lab, Live, PASSWORD, WAIT, broker, eventually, lab, sensors};
use crate::support::{basic, console, dump};

impl Lab {
    async fn entries(&self) -> Vec<HistorySummary> {
        self.fx.engine.history_idle().await;
        let query = HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 200,
        };
        self.fx.engine.history_list(query).await.unwrap().entries
    }

    /// The single entry written after the first `before`: waits for it, then checks no
    /// second one follows.
    async fn one_new_entry(&self, before: usize) -> HistorySummary {
        let start = Instant::now();
        while self.entries().await.len() <= before {
            assert!(start.elapsed() < WAIT, "no new history entry");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        let entries = self.entries().await;
        assert_eq!(entries.len(), before + 1, "{entries:?}");
        entries.into_iter().next().unwrap()
    }

    /// The stored JSONL body of entry `id`, line by line.
    async fn body_lines(&self, id: Id) -> Vec<String> {
        self.fx.engine.history_view("hist", id).await.unwrap();
        (self.fx.engine)
            .response_text("hist", TextMode::Raw, 0, 1_000_000)
            .await
            .unwrap()
            .lines
    }

    /// Console entries of the lab (its only request is the session's).
    fn console_count(&self) -> usize {
        console(&self.fx.engine).len()
    }

    /// Every console entry, as a debug dump.
    fn console_dump(&self) -> String {
        dump(&console(&self.fx.engine))
    }
}

fn rows(lines: &[String]) -> Vec<Value> {
    (lines.iter())
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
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

async fn closed(live: &mut Live) -> CloseBy {
    match live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await
    {
        SessionEvent::Closed { by, .. } => by,
        _ => unreachable!(),
    }
}

/// Closes the session and reads the events that follow `Closed`.
async fn close(live: &mut Live) {
    live.handle.close(None, None).await.unwrap();
    assert_eq!(closed(live).await, CloseBy::Client);
    live.drain(Duration::from_millis(300)).await;
}

fn origin(fx: &MqttFixture) -> String {
    format!("mqtt://127.0.0.1:{}", fx.addr.port())
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

// ---------------------------------------------------------------- one entry per session

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_to_d_session_writes_one_entry_with_mqtt_fields_and_the_password_masked() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    // The retained `sensors/temp` delivered on the spec subscription.
    row(&mut live, |m| {
        m.dir == MessageDir::Received && m.topic.as_deref() == Some("sensors/temp")
    })
    .await;
    (live.handle)
        .publish(MqttPublish {
            topic: "sensors/led".into(),
            payload: OutgoingMessage {
                format: MessageFormat::Text,
                text: "on".into(),
            },
            qos: 1,
            retain: false,
        })
        .await
        .unwrap();
    row(
        &mut live,
        is(MessageDir::Received, MessageKind::Ack, "PUBACK"),
    )
    .await;

    // AC-14.d: the CONNECT row's body is the JSON summary, password masked.
    let connect = live.event_row("CONNECT");
    let body = lab.fx.engine.session_message("t", connect.seq).unwrap();
    assert_eq!(json(&body.data)["password"], "***", "{}", body.data);
    assert!(!body.data.contains(PASSWORD), "{}", body.data);

    close(&mut live).await;

    // AC-14.a: one entry, the sent URL the broker origin.
    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().expect("no sent handshake");
    assert_eq!(sent.url, origin(&fx));

    // AC-14.b, literally: a line with `"topic":"sensors/temp"`, `"qos":1` and
    // `"retain":true` (the retained delivery), and a line with `"packet_id":1` (AC-14's
    // GIVEN: the session subscribes and publishes QoS 1).
    let lines = lab.body_lines(e.id).await;
    rows(&lines);
    assert!(
        lines.iter().any(|l| l.contains(r#""topic":"sensors/temp""#)
            && l.contains(r#""qos":1"#)
            && l.contains(r#""retain":true"#)),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains(r#""packet_id":1"#)),
        "{lines:?}"
    );

    // AC-14.c: the CONNECT line has `"password":"***"` (read with JSON string escapes
    // undone, wherever the line keeps the summary); the secret is nowhere in the entry
    // or the session's console entries.
    assert!(
        lines
            .iter()
            .map(|l| l.replace("\\\"", "\""))
            .any(|l| l.contains("CONNECT") && l.contains(r#""password":"***""#)),
        "{lines:?}"
    );
    assert!(!dump(&entry).contains(PASSWORD), "{entry:?}");
    assert!(!lines.join("\n").contains(PASSWORD), "{lines:?}");
    let consoles = lab.console_dump();
    assert!(!consoles.contains(PASSWORD), "{consoles}");
}

// ---------------------------------------------------------------- console per connect

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_each_connect_adds_one_console_entry_reconnect_included() {
    let fx = broker(MqttOptions::default());
    let lab = lab(vec![sensors(&fx.url())], None).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    assert_eq!(lab.console_count(), 1);

    fx.kill();
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    fx.restart();
    live.opened().await;
    eventually("the second console entry", || lab.console_count() >= 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(lab.console_count(), 2);
    let consoles = lab.console_dump();
    assert!(!consoles.contains(PASSWORD), "{consoles}");

    close(&mut live).await;
    let e = lab.one_new_entry(before).await;
    let lines = lab.body_lines(e.id).await;
    assert!(!lines.join("\n").contains(PASSWORD), "{lines:?}");
}

// ---------------------------------------------------------------- userinfo login

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_userinfo_password_is_nowhere_in_history_or_console() {
    let fx = broker(MqttOptions::default());
    let url = format!("mqtt://u1:pw1@127.0.0.1:{}", fx.addr.port());
    let mut r = sensors(&url);
    r.auth = Auth::None;
    let lab = lab(vec![r], None).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("t", 0).await;
    live.opened().await;
    close(&mut live).await;

    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().expect("no sent handshake");
    assert!(!sent.url.contains("u1:pw1"), "{}", sent.url);
    assert!(!dump(&entry).contains("pw1"), "{entry:?}");
    let lines = lab.body_lines(e.id).await;
    assert!(!lines.join("\n").contains("pw1"), "{lines:?}");
    let consoles = lab.console_dump();
    assert!(!consoles.contains("pw1"), "{consoles}");
}

// ---------------------------------------------------------------- refused session

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_refused_session_still_writes_one_entry() {
    let fx = broker(MqttOptions::default());
    let mut r = sensors(&fx.url());
    r.auth = basic("bad", "{{brokerPass}}");
    let lab = lab(vec![r], None).await;
    let before = lab.entries().await.len();
    let (opened, _rx, _cancel) = lab.try_open("t", 0).await;
    assert!(opened.is_err(), "the refused session opened");

    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    assert!(!dump(&entry).contains(PASSWORD), "{entry:?}");
}
