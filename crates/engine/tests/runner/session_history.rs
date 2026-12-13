//! Session message log and history.
//!
//! One history entry per session that opened, written when it closes. The WebSocket
//! server echoes every text and binary message on `/ws/chat` and answers 404 on other
//! paths; the SSE server is the one of `session_sse`.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use sendrook_engine::{CancellationToken, SessionHandle};
use sendrook_model::{
    HistoryQuery, HistorySettings, HistorySummary, Id, Item, KeyValue, MessageDir, MessageFormat,
    OutgoingMessage, RealtimeSpec, Request, RequestKind, SavedMessage, SecretScope, SessionEvent,
    SessionMessage, TextMode,
};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as WsRequest, Response as WsResponse,
};
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::session_sse::{
    WAIT, is_closed, live_prices, messages, next, open_fx, open_in, sse_server, until,
};
use crate::support::{
    Fx, bearer, collection, console, dump, environment, err_of, request, secret_var, var, workspace,
};

const TOKEN: &str = "tok-7f3a";
const JOIN: &str = r#"{"type":"join","room":"ops"}"#;
/// The saved message of `Chat stream`: a typed credential, not a secret variable.
const AUTH_MESSAGE: &str = r#"{"type":"auth","token":"abc123"}"#;

// ---------------------------------------------------------------- server

/// `127.0.0.1:<port>` of the echoing WebSocket server.
async fn ws_server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                // The callback type is tungstenite's.
                #[allow(clippy::result_large_err)]
                let callback =
                    |req: &WsRequest, resp: WsResponse| -> Result<WsResponse, ErrorResponse> {
                        if req.uri().path() == "/ws/chat" {
                            return Ok(resp);
                        }
                        let mut e = ErrorResponse::new(None);
                        *e.status_mut() = StatusCode::NOT_FOUND;
                        Err(e)
                    };
                let Ok(ws) = tokio_tungstenite::accept_hdr_async(tcp, callback).await else {
                    return;
                };
                let (mut sink, mut stream) = ws.split();
                while let Some(Ok(m)) = stream.next().await {
                    if (m.is_text() || m.is_binary()) && sink.send(m).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    host
}

// ---------------------------------------------------------------- fixture

/// Collection `Protocols` (Bearer `{{token}}`) with `Chat stream`
/// (`ws://{{wsHost}}/ws/chat?room=ops`, saved message `auth` = [`AUTH_MESSAGE`]),
/// `Missing` (`ws://{{wsHost}}/ws/404`) and
/// `Live prices` (sse `/sse/prices`); environment `Local` selected (`wsHost`, secret
/// `token` = `tok-7f3a`).
struct Hx {
    fx: Fx,
    _data: TempDir,
    local: Id,
    chat: Id,
    missing: Id,
    prices: Id,
}

fn ws_request(name: &str, path: &str) -> Request {
    let mut r = request(name, "GET", &format!("ws://{{{{wsHost}}}}{path}"));
    r.kind = RequestKind::Websocket;
    r
}

async fn hx() -> Hx {
    let ws_host = ws_server().await;
    let sse = sse_server().await;
    let mut chat = ws_request("Chat stream", "/ws/chat?room=ops");
    chat.headers = vec![KeyValue::new("X-Trace", "t1")];
    chat.realtime = Some(RealtimeSpec {
        messages: vec![SavedMessage {
            name: "auth".into(),
            format: MessageFormat::Json,
            text: AUTH_MESSAGE.into(),
        }],
        ..RealtimeSpec::default()
    });
    let missing = ws_request("Missing", "/ws/404");
    let prices = live_prices(&sse.host, "/sse/prices");
    let ids = (chat.id, missing.id, prices.id);
    let mut c = collection(
        "Protocols",
        vec![
            Item::Request(chat),
            Item::Request(missing),
            Item::Request(prices),
        ],
    );
    c.auth = bearer("{{token}}");
    let mut model = workspace(vec![c]);
    let env = environment("Local", vec![var("wsHost", &ws_host), secret_var("token")]);
    let local = env.id;
    model.environments = vec![env];
    let (fx, data) = open_fx(&model).await;
    fx.select(local).await;
    fx.engine
        .secret_set(
            SecretScope::Environment { id: local },
            "token".into(),
            TOKEN.into(),
        )
        .await
        .unwrap();
    Hx {
        fx,
        _data: data,
        local,
        chat: ids.0,
        missing: ids.1,
        prices: ids.2,
    }
}

type Open = (
    SessionHandle,
    mpsc::Receiver<SessionEvent>,
    CancellationToken,
);

impl Hx {
    async fn open(&self, id: Id) -> Open {
        let (r, rx, cancel) = open_in(&self.fx, "t", id).await;
        match r {
            Ok(h) => (h, rx, cancel),
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        }
    }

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

    /// Entries newer than the first `before`, waiting for at least one.
    async fn new_entries(&self, before: usize) -> Vec<HistorySummary> {
        let start = Instant::now();
        loop {
            let entries = self.entries().await;
            if entries.len() > before {
                let n = entries.len() - before;
                return entries.into_iter().take(n).collect();
            }
            assert!(start.elapsed() < WAIT, "no new history entry");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The stored body of entry `id`, line by line.
    async fn body_lines(&self, id: Id) -> Vec<String> {
        self.fx.engine.history_view("hist", id).await.unwrap();
        (self.fx.engine)
            .response_text("hist", TextMode::Raw, 0, 1_000_000)
            .await
            .unwrap()
            .lines
    }
}

fn rows(lines: &[String]) -> Vec<Value> {
    (lines.iter())
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

/// A message as its JSONL row reads it (`dir`/`kind` as serialized).
fn row_of(m: &SessionMessage) -> Value {
    serde_json::json!({
        "seq": m.seq,
        "dir": serde_json::to_value(m.dir).unwrap(),
        "at": m.at_unix_us,
        "kind": serde_json::to_value(m.kind).unwrap(),
        "size": m.size,
        "text": m.preview,
    })
}

fn msg(format: MessageFormat, text: &str) -> OutgoingMessage {
    OutgoingMessage {
        format,
        text: text.into(),
    }
}

/// Sends `m`, waits for its echo, disconnects; every event of the session.
async fn echo_and_disconnect(h: &Hx, m: OutgoingMessage) -> Vec<SessionEvent> {
    let (handle, mut rx, _cancel) = h.open(h.chat).await;
    let mut events = until(&mut rx, |e| matches!(e, SessionEvent::Open { .. })).await;
    handle.send(m).await.unwrap();
    events.extend(
        until(
            &mut rx,
            |e| matches!(e, SessionEvent::Message(m) if m.dir == MessageDir::Received),
        )
        .await,
    );
    handle.close(None, None).await.unwrap();
    events.extend(until(&mut rx, is_closed).await);
    events
}

// ---------------------------------------------------------------- AC-14

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_closed_session_writes_one_get_101_entry_with_the_jsonl_log() {
    let h = hx().await;
    let before = h.entries().await.len();
    let (handle, mut rx, _cancel) = h.open(h.chat).await;
    let mut events = until(&mut rx, |e| matches!(e, SessionEvent::Open { .. })).await;
    handle.send(msg(MessageFormat::Json, JOIN)).await.unwrap();
    events.extend(
        until(
            &mut rx,
            |e| matches!(e, SessionEvent::Message(m) if m.dir == MessageDir::Received),
        )
        .await,
    );
    // Nothing is written while the session is open.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.entries().await.len(), before);
    handle.close(None, None).await.unwrap();
    events.extend(until(&mut rx, is_closed).await);
    // Late messages (the close line) may follow `Closed`.
    while let Ok(Some(e)) = tokio::time::timeout(Duration::from_millis(300), rx.recv()).await {
        events.push(e);
    }

    let entries = h.new_entries(before).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.entries().await.len(), before + 1, "{entries:?}");
    let e = &entries[0];
    assert_eq!(e.request_id, h.chat);
    assert_eq!(e.method, "GET");
    assert!(e.url.ends_with("/ws/chat?room=ops"), "{}", e.url);
    assert_eq!(e.status, Some(101));
    let entry = h.fx.engine.history_get(e.id).await.unwrap();
    assert_eq!(entry.response.as_ref().map(|r| r.status), Some(101));
    assert_eq!(entry.sent.as_ref().map(|s| s.method.as_str()), Some("GET"));

    let got = rows(&h.body_lines(e.id).await);
    let want: Vec<Value> = messages(&events).iter().map(row_of).collect();
    assert_eq!(got, want);
    let shape: Vec<(&str, &str)> = (got.iter())
        .map(|r| (r["dir"].as_str().unwrap(), r["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        shape,
        [
            ("info", "open"),
            ("sent", "text"),
            ("received", "text"),
            ("info", "close")
        ]
    );
    assert_eq!(
        (got[1]["size"].as_u64(), got[1]["text"].as_str()),
        (Some(28), Some(JOIN))
    );
    assert_eq!(got[2]["text"].as_str(), Some(JOIN));

    // The console has the handshake only, masked.
    let handshakes: Vec<_> = (console(&h.fx.engine).into_iter())
        .filter(|c| c.request_id == h.chat)
        .collect();
    assert_eq!(handshakes.len(), 1, "{handshakes:?}");
    let text = dump(&handshakes);
    assert!(!text.contains(TOKEN), "{text}");
    assert!(!text.contains("join"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_every_row_has_exactly_the_six_keys_and_binary_is_base64() {
    let h = hx().await;
    let before = h.entries().await.len();
    echo_and_disconnect(&h, msg(MessageFormat::Binary, "AAEC")).await;
    let e = h.new_entries(before).await.remove(0);
    let got = rows(&h.body_lines(e.id).await);
    assert!(!got.is_empty());
    let want: BTreeSet<&str> = ["seq", "dir", "at", "kind", "size", "text"].into();
    for r in &got {
        let keys: BTreeSet<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, want, "{r}");
    }
    for dir in ["sent", "received"] {
        let bin = (got.iter())
            .find(|r| r["dir"] == dir && r["kind"] == "binary")
            .unwrap_or_else(|| panic!("no {dir} binary row in {got:?}"));
        assert_eq!(bin["text"], "AAEC", "{bin}");
        assert_eq!(bin["size"], 3, "{bin}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_authorization_and_secret_in_message_json_are_masked() {
    let h = hx().await;
    let before = h.entries().await.len();
    let secret = format!(r#"{{"token":"{TOKEN}"}}"#);
    echo_and_disconnect(&h, msg(MessageFormat::Json, &secret)).await;
    let e = h.new_entries(before).await.remove(0);
    let entry = h.fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().expect("no sent handshake");
    let auth: Vec<_> = (sent.headers.iter())
        .filter(|h| h.name.eq_ignore_ascii_case("authorization"))
        .map(|h| h.value.clone())
        .collect();
    assert_eq!(auth.len(), 1, "{auth:?}");
    assert!(auth[0].contains("***"), "{auth:?}");
    assert!(!format!("{entry:?}").contains(TOKEN));

    let lines = h.body_lines(e.id).await;
    assert!(!lines.join("\n").contains(TOKEN), "{lines:?}");
    let got = rows(&lines);
    let sent_row = (got.iter())
        .find(|r| r["dir"] == "sent")
        .unwrap_or_else(|| panic!("no sent row in {got:?}"));
    let text: Value = serde_json::from_str(sent_row["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["token"], "***", "{sent_row}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_secret_escaped_in_the_jsonl_line_is_masked() {
    let h = hx().await;
    let secret = r#"p"w\1"#;
    (h.fx.engine)
        .secret_set(
            SecretScope::Environment { id: h.local },
            "token".into(),
            secret.into(),
        )
        .await
        .unwrap();
    let before = h.entries().await.len();
    echo_and_disconnect(&h, msg(MessageFormat::Text, &format!("key={secret}"))).await;
    let e = h.new_entries(before).await.remove(0);
    let lines = h.body_lines(e.id).await.join("\n");
    assert!(!lines.contains(r#"p\"w\\1"#), "{lines}");
    assert!(!lines.contains(secret), "{lines}");
    assert!(lines.contains("key=***"), "{lines}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_saved_message_credentials_are_masked_in_the_entry_request() {
    let h = hx().await;
    let before = h.entries().await.len();
    echo_and_disconnect(&h, msg(MessageFormat::Json, JOIN)).await;
    let e = h.new_entries(before).await.remove(0);
    let entry = h.fx.engine.history_get(e.id).await.unwrap();
    assert!(!format!("{entry:?}").contains("abc123"), "{entry:?}");
    let saved = &entry.request.realtime.as_ref().unwrap().messages[0];
    let text: Value = serde_json::from_str(&saved.text).unwrap();
    assert_eq!(text["token"], "***", "{}", saved.text);
    assert_eq!(text["type"], "auth", "{}", saved.text);

    let opened = h.fx.engine.history_open("hist", e.id).await.unwrap();
    let fields: Vec<&str> = (opened.warnings.iter())
        .filter(|d| d.code == "history.masked_fields")
        .filter_map(|d| d.args.get("fields").map(String::as_str))
        .collect();
    assert!(
        fields.iter().any(|f| f.contains("messages.auth")),
        "{:?}",
        opened.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_long_log_is_cut_at_max_body_bytes_and_marked_truncated() {
    let h = hx().await;
    let before = h.entries().await.len();
    let (handle, mut rx, _cancel) = h.open(h.chat).await;
    let echoed = Arc::new(AtomicUsize::new(0));
    let count = echoed.clone();
    let reader = tokio::spawn(async move {
        loop {
            let e = next(&mut rx).await;
            if matches!(&e, SessionEvent::Message(m) if m.dir == MessageDir::Received) {
                count.fetch_add(1, Ordering::SeqCst);
            }
            if is_closed(&e) {
                return;
            }
        }
    });
    let kib = "k".repeat(1024);
    for _ in 0..2000 {
        handle.send(msg(MessageFormat::Text, &kib)).await.unwrap();
    }
    let start = Instant::now();
    while echoed.load(Ordering::SeqCst) < 2000 {
        assert!(start.elapsed() < Duration::from_secs(30), "echoes missing");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    handle.close(None, None).await.unwrap();
    reader.await.unwrap();

    let e = h.new_entries(before).await.remove(0);
    assert!(e.truncated, "{e:?}");
    let max = HistorySettings::default().max_body_bytes;
    let stored: u64 = (h.body_lines(e.id).await.iter())
        .map(|l| l.len() as u64 + 1)
        .sum();
    assert!(stored <= max + 1, "{stored} > {max}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_failed_handshake_writes_no_entry_and_sse_writes_one_200_entry() {
    let h = hx().await;
    let before = h.entries().await.len();
    let (r, _rx, _cancel) = open_in(&h.fx, "t", h.missing).await;
    assert_eq!(err_of(r).code(), "ws.handshake_failed");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.entries().await.len(), before);
    let failed: Vec<_> = (console(&h.fx.engine).into_iter())
        .filter(|c| c.request_id == h.missing)
        .collect();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].error.is_some(), "{failed:?}");

    // Three connections (two streams, then 204) make one entry.
    let (_handle, mut rx, _cancel) = h.open(h.prices).await;
    until(&mut rx, is_closed).await;
    let entries = h.new_entries(before).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.entries().await.len(), before + 1, "{entries:?}");
    let e = &entries[0];
    assert_eq!(e.request_id, h.prices);
    assert_eq!((e.method.as_str(), e.status), ("GET", Some(200)));
    let got = rows(&h.body_lines(e.id).await);
    for text in ["keep-alive", "resumed"] {
        assert!(
            got.iter()
                .any(|r| r["dir"] == "received" && r["text"] == text),
            "{text} missing in {got:?}"
        );
    }
}
