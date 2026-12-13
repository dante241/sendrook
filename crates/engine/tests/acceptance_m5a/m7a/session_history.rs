//! AC-14: one history entry per session that opened.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use sendrook_model::{
    HistorySettings, HistorySummary, MessageDir, MessageKind, SendContext, TextMode,
};
use serde_json::Value;

use super::support::*;

async fn open(fx: &Proto, tab: &str, id: sendrook_model::Id) -> Live {
    match open_live(&fx.engine, tab, id, SendContext::default()).await {
        Ok(live) => live,
        Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
    }
}

/// History entries newer than the first `before`, waiting (≤ 5 s) for at least one.
async fn new_entries(fx: &Proto, before: usize) -> Vec<HistorySummary> {
    let until = Instant::now() + WAIT;
    loop {
        fx.engine.history_idle().await;
        let page = fx.engine.history_list(history_query()).await.unwrap();
        if page.entries.len() > before {
            let n = page.entries.len() - before;
            return page.entries.into_iter().take(n).collect();
        }
        assert!(Instant::now() < until, "no new history entry");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The stored body of history entry `id`, line by line.
async fn body_lines(fx: &Proto, id: sendrook_model::Id) -> Vec<String> {
    fx.engine.history_view("hist", id).await.unwrap();
    fx.engine
        .response_text("hist", TextMode::Raw, 0, 1000)
        .await
        .unwrap()
        .lines
}

fn rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

async fn join_and_disconnect(fx: &Proto, payload: &str) {
    let mut live = open(fx, "t", fx.ids.chat).await;
    live.opened().await;
    live.handle.send(json_msg(payload)).await.unwrap();
    live.message(|m| m.dir == MessageDir::Received).await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_one_entry_with_jsonl_log() {
    let fx = proto().await;
    let before = fx.history_count().await;
    let join = r#"{"type":"join","room":"ops"}"#;
    join_and_disconnect(&fx, join).await;
    let entries = new_entries(&fx, before).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = &entries[0];
    assert_eq!(e.method, "GET");
    assert!(e.url.contains("/ws/chat"), "{}", e.url);
    assert_eq!(e.status, Some(101));
    let rows = rows(&body_lines(&fx, e.id).await);
    assert_eq!(rows.first().unwrap()["kind"], "open");
    let sent = rows.iter().find(|r| r["dir"] == "sent").unwrap();
    assert_eq!(sent["size"], 28);
    assert_eq!(sent["text"], join);
    assert!(rows.iter().any(|r| r["dir"] == "received"));
    assert_eq!(rows.last().unwrap()["kind"], "close");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_jsonl_keys_and_binary_base64() {
    let fx = proto().await;
    let before = fx.history_count().await;
    let mut live = open(&fx, "t", fx.ids.chat).await;
    live.opened().await;
    live.handle.send(binary_msg("AAEC")).await.unwrap();
    live.message(|m| m.dir == MessageDir::Received && m.kind == MessageKind::Binary)
        .await;
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let e = new_entries(&fx, before).await.remove(0);
    let rows = rows(&body_lines(&fx, e.id).await);
    let want: BTreeSet<&str> = ["seq", "dir", "at", "kind", "size", "text"].into();
    for r in &rows {
        let keys: BTreeSet<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, want, "{r}");
    }
    let bin = rows
        .iter()
        .find(|r| r["dir"] == "sent" && r["kind"] == "binary")
        .unwrap();
    assert_eq!(bin["text"], "AAEC");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_authorization_and_secret_values_masked() {
    let fx = proto().await;
    let before = fx.history_count().await;
    join_and_disconnect(&fx, &format!("{{\"token\":\"{TOKEN}\"}}")).await;
    let e = new_entries(&fx, before).await.remove(0);
    let entry = fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().unwrap();
    let auth = sent_values(sent, "Authorization");
    assert_eq!(auth.len(), 1);
    assert!(
        auth[0].contains("***") && !auth[0].contains(TOKEN),
        "{auth:?}"
    );
    let lines = body_lines(&fx, e.id).await.join("\n");
    assert!(lines.contains("***"), "{lines}");
    assert!(!lines.contains(TOKEN), "{lines}");
    assert!(!format!("{entry:?}").contains(TOKEN));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_sensitive_json_keys_masked() {
    let fx = proto().await;
    let before = fx.history_count().await;
    join_and_disconnect(&fx, r#"{"password":"hunter2","note":"ok"}"#).await;
    let e = new_entries(&fx, before).await.remove(0);
    let lines = body_lines(&fx, e.id).await;
    assert!(!lines.join("\n").contains("hunter2"), "{lines:?}");
    let rows = rows(&lines);
    let sent = rows.iter().find(|r| r["dir"] == "sent").unwrap();
    let text: Value = serde_json::from_str(sent["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["password"], "***", "{sent}");
    assert_eq!(text["note"], "ok", "{sent}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_long_log_cut_at_max_body_bytes() {
    let fx = proto().await;
    let before = fx.history_count().await;
    let mut live = open(&fx, "t", fx.ids.chat).await;
    live.opened().await;
    let kib = "k".repeat(1024);
    for _ in 0..2000 {
        live.handle.send(text_msg(&kib)).await.unwrap();
    }
    let mut received = 0;
    while received < 2000 {
        if let sendrook_model::SessionEvent::Message(m) = live.next().await
            && m.dir == MessageDir::Received
        {
            received += 1;
        }
    }
    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    let e = new_entries(&fx, before).await.remove(0);
    assert!(e.truncated);
    let max = HistorySettings::default().max_body_bytes;
    let stored: u64 = body_lines(&fx, e.id)
        .await
        .iter()
        .map(|l| l.len() as u64 + 1)
        .sum();
    assert!(stored <= max + 1, "{stored} > {max}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_failed_handshake_no_entry_sse_entry_200() {
    let mut missing = None;
    let fx = proto_with(|ws, _| missing = Some(add(ws, ws_request("Missing", "/ws/404")))).await;
    let history = fx.history_count().await;
    let console = fx.console().len();
    let r = open_live(&fx.engine, "t", missing.unwrap(), SendContext::default()).await;
    if let Ok(mut live) = r {
        live.closed().await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fx.history_count().await, history);
    let entries = fx.console();
    assert_eq!(entries.len(), console + 1);
    assert!(entries.last().unwrap().error.is_some());

    let mut live = open(&fx, "s", fx.ids.prices).await;
    live.closed().await;
    let e = new_entries(&fx, history).await;
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].status, Some(200));
}
