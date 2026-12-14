//! History of Socket.IO and graphql-ws sessions.
//!
//! One entry per session (written when it closes) whose body is the message log as
//! JSONL; secrets masked to `***`. The environment `Local` holds the secret `apiKey` =
//! `k-7d1e`; the requests use it as bearer token and in the Socket.IO `auth` / graphql-ws
//! `init_payload`. Servers are the engine's `fixture` servers (see `sio_session`,
//! `sio_events`, `gql_subscription` for what they answer).

use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::{self, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioOptions};
use sendrook_engine::{CancellationToken, EngineShared};
use sendrook_model::{
    Body, CloseBy, GraphqlWsSpec, HistoryEntry, HistoryQuery, HistorySummary, Id, Item, MessageDir,
    MessageKind, Request, RequestKind, SecretScope, SendContext, SessionEvent, SessionMessage,
    SioEmit, SocketioSpec, TextMode,
};
use sendrook_script::Limits;
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;

use crate::sio_session::{Live, WAIT, eventually};
use crate::support::{
    Fx, bearer, collection, console, dump, environment, request, secret_var, store, team_options,
    workspace,
};

const SECRET: &str = "k-7d1e";

// ---------------------------------------------------------------- model

/// `SIO Notifications`: Socket.IO at `url`, bearer and auth `{"token": apiKey}`.
fn notifications(url: &str) -> Request {
    let mut r = request("SIO Notifications", "GET", url);
    r.kind = RequestKind::Socketio;
    r.auth = bearer("{{apiKey}}");
    r.socketio = Some(SocketioSpec {
        auth: r#"{"token":"{{apiKey}}"}"#.into(),
        ..SocketioSpec::default()
    });
    r
}

/// `Prices`: the `OnPrice` subscription at `url`, bearer and init payload with `apiKey`.
fn prices(url: &str) -> Request {
    let mut r = request("Prices", "POST", url);
    r.kind = RequestKind::Graphql;
    r.auth = bearer("{{apiKey}}");
    r.body = Body::Graphql {
        query: "subscription OnPrice { price(symbol: \"BTC\") { value at } }".into(),
        variables: String::new(),
        operation_name: Some("OnPrice".into()),
        extra: Default::default(),
    };
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token":"{{apiKey}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

struct Lab {
    fx: Fx,
    _data: TempDir,
    ids: Vec<Id>,
}

/// A workspace with `requests` and environment `Local` (secret `apiKey` = `k-7d1e`),
/// selected.
async fn lab(requests: Vec<Request>) -> Lab {
    let ids = requests.iter().map(|r| r.id).collect();
    let items = requests.into_iter().map(Item::Request).collect();
    let mut ws = workspace(vec![collection("Dialects", items)]);
    let env = environment("Local", vec![secret_var("apiKey")]);
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store, data.path(), Limits::default());
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    (fx.engine)
        .secret_set(
            SecretScope::Environment { id: local },
            "apiKey".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Lab {
        fx,
        _data: data,
        ids,
    }
}

impl Lab {
    async fn open(&self, tab: &str, index: usize) -> Live {
        let (tx, rx) = mpsc::channel(256);
        let cancel = CancellationToken::new();
        let opened = (self.fx.engine)
            .open_session(
                tab,
                self.ids[index],
                SendContext::default(),
                tx,
                cancel.clone(),
            )
            .await;
        let handle = match opened {
            Ok(handle) => handle,
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        };
        Live {
            handle,
            rx,
            cancel,
            seen: Vec::new(),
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

    fn console_count(&self, index: usize) -> usize {
        (console(&self.fx.engine).into_iter())
            .filter(|c| c.request_id == self.ids[index])
            .count()
    }
}

fn rows(lines: &[String]) -> Vec<Value> {
    (lines.iter())
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

/// Every string value of a JSONL row.
fn strings(row: &Value) -> Vec<&str> {
    (row.as_object().unwrap().values())
        .filter_map(Value::as_str)
        .collect()
}

/// The `authorization` values of the entry's sent handshake.
fn authorization(entry: &HistoryEntry) -> Vec<String> {
    let sent = entry.sent.as_ref().expect("no sent handshake");
    (sent.headers.iter())
        .filter(|h| h.name.eq_ignore_ascii_case("authorization"))
        .map(|h| h.value.clone())
        .collect()
}

fn is(m: &SessionMessage, dir: MessageDir, kind: MessageKind, event: &str) -> bool {
    (m.dir, m.kind) == (dir, kind) && m.event.as_deref() == Some(event)
}

/// Reads events for a short while after `Closed` (the close row may follow it).
async fn settle(live: &mut Live) {
    live.drain(Duration::from_millis(300)).await;
}

// ---------------------------------------------------------------- Socket.IO

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_to_e_sio_session_writes_one_masked_entry_with_event_and_ack_rows() {
    let server = sio::spawn(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin?token=1"))]).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    // AC-15.e: one console entry for the connect.
    assert_eq!(lab.console_count(0), 1);

    (live.handle)
        .emit(SioEmit {
            event: "join".into(),
            args: "[\"ops\"]".into(),
            ack: true,
        })
        .await
        .unwrap();
    live.row(|m| (m.dir, m.kind) == (MessageDir::Received, MessageKind::Ack))
        .await;
    let notify = live
        .row(|m| is(m, MessageDir::Received, MessageKind::Event, "notify"))
        .await;
    // AC-15.d: the full frame of the row.
    let body = lab.fx.engine.session_message("a", notify.seq).unwrap();
    assert_eq!(body.data, r#"42/admin,["notify",{"room":"ops","n":1}]"#);

    live.handle.close(None, None).await.unwrap();
    assert_eq!(live.closed().await, CloseBy::Client);
    settle(&mut live).await;

    // AC-15.a: one entry, the sent URL masked, the wire handshake not.
    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    let sent = entry.sent.as_ref().expect("no sent handshake");
    assert_eq!(
        sent.url,
        format!(
            "ws://{}/socket.io/?token=***&EIO=4&transport=websocket",
            server.addr
        )
    );
    let wire: Vec<String> = (server.handshakes().into_iter())
        .map(|h| h.path_and_query)
        .collect();
    assert_eq!(wire, ["/socket.io/?token=1&EIO=4&transport=websocket"]);

    // AC-15.b: the event rows carry `event` and `ack_id`.
    let lines = lab.body_lines(e.id).await;
    let got = rows(&lines);
    assert!(
        got.iter().any(|r| r["event"] == "join" && r["ack_id"] == 1),
        "{got:?}"
    );
    assert!(got.iter().any(|r| r["event"] == "notify"), "{got:?}");

    // AC-15.c: the secret is nowhere in the entry.
    assert_eq!(authorization(&entry), ["***"]);
    // The CONNECT the client sends, not the server's reply.
    let connect: Vec<&str> = (got.iter())
        .filter(|r| r["dir"] == "sent")
        .flat_map(strings)
        .filter(|s| s.starts_with("40/admin,"))
        .collect();
    assert!(!connect.is_empty(), "no CONNECT row in {got:?}");
    for c in &connect {
        assert_eq!(*c, r#"40/admin,{"token":"***"}"#);
    }
    assert!(!dump(&entry).contains(SECRET), "{entry:?}");
    assert!(!lines.join("\n").contains(SECRET), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_each_reconnect_adds_one_console_entry_and_the_session_one_history_entry() {
    let server = sio::spawn(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    assert_eq!(lab.console_count(0), 1);

    server.kill();
    server.restart();
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    live.opened().await;
    eventually("the second console entry", || lab.console_count(0) >= 2).await;
    assert_eq!(lab.console_count(0), 2);

    live.handle.close(None, None).await.unwrap();
    live.closed().await;
    settle(&mut live).await;
    let e = lab.one_new_entry(before).await;
    let lines = lab.body_lines(e.id).await;
    assert!(!lines.join("\n").contains(SECRET), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_refused_connect_before_open_still_writes_one_entry() {
    let server = sio::spawn(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/private"))]).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("a", 0).await;
    let by = live.closed().await;
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
    assert_eq!(live.opens(), 0, "{:?}", live.seen);
    settle(&mut live).await;

    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    assert!(!dump(&entry).contains(SECRET), "{entry:?}");
    let lines = lab.body_lines(e.id).await;
    assert!(!lines.join("\n").contains(SECRET), "{lines:?}");
}

// ---------------------------------------------------------------- graphql-ws

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_c_d_subscription_writes_one_entry_with_op_id_rows_and_masked_init() {
    let server = graphql_ws::spawn(GqlOptions::default());
    let lab = lab(vec![prices(&server.url())]).await;
    let before = lab.entries().await.len();
    let mut live = lab.open("g", 0).await;
    live.opened().await;
    assert_eq!(lab.console_count(0), 1);
    let mut next = Vec::new();
    while next.len() < 3 {
        next.push(
            live.row(|m| is(m, MessageDir::Received, MessageKind::Data, "next"))
                .await,
        );
    }

    // AC-15.d: the full `next` frame; its preview is the payload.
    let body = lab.fx.engine.session_message("g", next[0].seq).unwrap();
    // The fixture writes `next` i as `json!({id, type, payload}).to_string()` with
    // payload `{"data":{"price":{"value":100+i,"at":"t<i>"}}}`: the same text here.
    let sent = serde_json::json!({
        "id": "1",
        "type": "next",
        "payload": { "data": { "price": { "value": 101, "at": "t1" } } },
    })
    .to_string();
    assert_eq!(body.data, sent);
    let frame: Value = serde_json::from_str(&body.data).unwrap();
    let payload: Value = serde_json::from_str(&next[0].preview).unwrap();
    assert_eq!(frame["payload"], payload, "{frame}");

    live.handle.close(None, None).await.unwrap();
    assert_eq!(live.closed().await, CloseBy::Client);
    settle(&mut live).await;

    let e = lab.one_new_entry(before).await;
    let entry = lab.fx.engine.history_get(e.id).await.unwrap();
    let lines = lab.body_lines(e.id).await;
    let got = rows(&lines);
    // AC-15.b
    assert!(got.iter().any(|r| r["op_id"] == "1"), "{got:?}");

    // AC-15.c: header and `connection_init` masked, the secret nowhere.
    assert_eq!(authorization(&entry), ["***"]);
    let inits: Vec<Value> = (got.iter())
        .flat_map(strings)
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v["type"] == "connection_init")
        .collect();
    assert!(!inits.is_empty(), "no connection_init row in {got:?}");
    for init in &inits {
        assert_eq!(init["payload"]["token"], "***", "{init}");
    }
    assert!(!dump(&entry).contains(SECRET), "{entry:?}");
    assert!(!lines.join("\n").contains(SECRET), "{lines:?}");
}
