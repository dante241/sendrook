//! GraphQL subscriptions over graphql-ws against the fixture server.
//!
//! The frames the client writes are read from the server's record (`frames()`,
//! `closes()`); the log rows and session events from the session's channel.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::{CancellationToken, EngineShared, SessionHandle};
use sendrook_model::{
    Body, CloseBy, ErrorInfo, GraphqlWsProtocol, GraphqlWsSpec, Item, MessageDir, MessageFormat,
    MessageKind, OutgoingMessage, Request, RequestKind, SendContext, SessionEvent,
    SessionHandshake, SessionMessage, TrustDecision, Variable,
};
use sendrook_script::Limits;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc;

use crate::support::{
    Fx, bearer, both, collection, environment, request, store, team_options, var, workspace,
};

const TOKEN: &str = "k-7d1e";
const PRICES_QUERY: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";
/// How long one event may take (Fixture chung: `recv` bounded at 5 s).
const WAIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- model

/// `Prices`: a GraphQL subscription at `url`, bearer `k-7d1e`, init payload with the token.
fn prices(url: &str) -> Request {
    let mut r = request("Prices", "POST", url);
    r.kind = RequestKind::Graphql;
    r.auth = bearer(TOKEN);
    r.body = Body::Graphql {
        query: PRICES_QUERY.into(),
        variables: String::new(),
        operation_name: Some("OnPrice".into()),
        extra: Default::default(),
    };
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token": "{{token}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

/// `Prices` with another subscription (`Once`, `Boom`).
fn named(url: &str, name: &str) -> Request {
    let mut r = prices(url);
    r.body = Body::Graphql {
        query: format!("subscription {name} {{ price {{ value }} }}"),
        variables: String::new(),
        operation_name: Some(name.into()),
        extra: Default::default(),
    };
    r
}

/// `Prices legacy`.
fn prices_legacy(url: &str) -> Request {
    let mut r = prices(url);
    gql_ws(&mut r).protocol = GraphqlWsProtocol::Legacy;
    r
}

fn gql_ws(r: &mut Request) -> &mut GraphqlWsSpec {
    r.graphql_ws.get_or_insert_with(GraphqlWsSpec::default)
}

fn gql() -> GqlFixture {
    graphql_ws::spawn(GqlOptions::default())
}

fn accepting(accept: Vec<&'static str>) -> GqlFixture {
    graphql_ws::spawn(GqlOptions {
        accept,
        ..GqlOptions::default()
    })
}

// ---------------------------------------------------------------- session

struct Live {
    _fx: Fx,
    _data: TempDir,
    _cancel: CancellationToken,
    handle: SessionHandle,
    rx: mpsc::Receiver<SessionEvent>,
}

/// Opens `request` in a workspace with environment `Local` (`token` = `k-7d1e`, then
/// `vars`), trusted when `trust`; panics when `open_session` fails.
async fn open(request: Request, vars: Vec<Variable>, trust: bool) -> Live {
    let id = request.id;
    let mut ws = workspace(vec![collection("Realtime", vec![Item::Request(request)])]);
    let mut all = vec![var("token", TOKEN)];
    all.extend(vars);
    let env = environment("Local", all);
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store, data.path(), Limits::default());
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    if trust {
        (fx.engine)
            .set_workspace_trust(TrustDecision::Trust)
            .await
            .unwrap();
    }
    let (tx, rx) = mpsc::channel(256);
    let cancel = CancellationToken::new();
    let opened = (fx.engine)
        .open_session("t", id, SendContext::default(), tx, cancel.clone())
        .await;
    let handle = match opened {
        Ok(handle) => handle,
        Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
    };
    Live {
        _fx: fx,
        _data: data,
        _cancel: cancel,
        handle,
        rx,
    }
}

impl Live {
    async fn event_within(&mut self, wait: Duration) -> SessionEvent {
        match tokio::time::timeout(wait, self.rx.recv()).await {
            Ok(Some(event)) => event,
            Ok(None) => panic!("the session channel closed"),
            Err(_) => panic!("no session event within {wait:?}"),
        }
    }

    /// Events up to the first one `f` picks, and what it picked.
    async fn until<T>(
        &mut self,
        wait: Duration,
        mut f: impl FnMut(&SessionEvent) -> Option<T>,
    ) -> (Vec<SessionEvent>, T) {
        let mut seen = Vec::new();
        loop {
            let event = self.event_within(wait).await;
            if let Some(found) = f(&event) {
                return (seen, found);
            }
            seen.push(event);
        }
    }

    /// The rows logged before `Open`, and its handshake.
    async fn opened(&mut self) -> (Vec<SessionMessage>, SessionHandshake) {
        let (seen, handshake) = self
            .until(WAIT, |e| match e {
                SessionEvent::Open { handshake } => Some(handshake.clone()),
                _ => None,
            })
            .await;
        (rows(&seen), handshake)
    }

    /// The events before `Closed`, and how it closed.
    async fn closed_within(&mut self, wait: Duration) -> (Vec<SessionEvent>, CloseBy) {
        self.until(wait, |e| match e {
            SessionEvent::Closed { by, .. } => Some(by.clone()),
            _ => None,
        })
        .await
    }

    async fn closed(&mut self) -> (Vec<SessionEvent>, CloseBy) {
        self.closed_within(WAIT).await
    }

    /// Rows up to and including the `n`-th one `f` accepts.
    async fn rows_until(
        &mut self,
        n: usize,
        f: impl Fn(&SessionMessage) -> bool,
    ) -> Vec<SessionMessage> {
        let mut all = Vec::new();
        let mut hits = 0;
        while hits < n {
            if let SessionEvent::Message(m) = self.event_within(WAIT).await {
                hits += usize::from(f(&m));
                all.push(m);
            }
        }
        all
    }
}

fn rows(events: &[SessionEvent]) -> Vec<SessionMessage> {
    (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

fn no_reconnecting(events: &[SessionEvent]) {
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. })),
        "{events:?}"
    );
}

fn is_event(m: &SessionMessage, dir: MessageDir, event: &str) -> bool {
    m.dir == dir && m.event.as_deref() == Some(event)
}

fn find<'a>(rows: &'a [SessionMessage], dir: MessageDir, event: &str) -> &'a SessionMessage {
    (rows.iter())
        .find(|m| is_event(m, dir, event))
        .unwrap_or_else(|| panic!("no {dir:?} `{event}` row in {rows:?}"))
}

fn error_of(by: &CloseBy) -> &ErrorInfo {
    match by {
        CloseBy::Error { error } => error,
        other => panic!("closed by {other:?}, not by an error"),
    }
}

fn detail<'a>(e: &'a ErrorInfo, key: &str) -> Option<&'a str> {
    e.detail.get(key).map(String::as_str)
}

/// Polls `read` until `ready` holds or 5 s pass.
async fn eventually<T: std::fmt::Debug>(read: impl Fn() -> T, ready: impl Fn(&T) -> bool) -> T {
    let until = Instant::now() + WAIT;
    loop {
        let value = read();
        if ready(&value) {
            return value;
        }
        assert!(Instant::now() < until, "still {value:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The first `n` text frames the server got, raw.
async fn raw_frames(server: &GqlFixture, n: usize) -> Vec<String> {
    eventually(|| server.frames(), |f| f.len() >= n).await
}

/// The first `n` text frames the server got, as JSON.
async fn frames(server: &GqlFixture, n: usize) -> Vec<Value> {
    (raw_frames(server, n).await.iter())
        .map(|f| serde_json::from_str(f).unwrap_or_else(|e| panic!("{f}: {e}")))
        .collect()
}

async fn closes(server: &GqlFixture) -> Vec<(u16, String)> {
    eventually(|| server.closes(), |c| !c.is_empty()).await
}

fn price(i: u64) -> Value {
    json!({ "data": { "price": { "value": 100 + i, "at": format!("t{i}") } } })
}

fn parsed(preview: &str) -> Value {
    assert!(!preview.contains('\n'), "not one line: {preview}");
    serde_json::from_str(preview).unwrap_or_else(|e| panic!("{preview}: {e}"))
}

// ---------------------------------------------------------------- graphql-transport-ws

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_to_f_modern_subscription_inits_subscribes_streams_and_completes_on_close() {
    let server = gql();
    let mut live = open(prices(&server.url()), vec![], false).await;

    // AC-05.c: Open after connection_ack arrived, never before; the ack row follows Open.
    let (before, handshake) = live.opened().await;
    assert_eq!(
        handshake.subprotocol.as_deref(),
        Some("graphql-transport-ws")
    );
    assert!(
        !before
            .iter()
            .any(|m| is_event(m, MessageDir::Received, "connection_ack")),
        "{before:?}"
    );
    assert!(!server.frames().is_empty());

    // AC-05.b, AC-05.d: the first two frames.
    let sent = frames(&server, 2).await;
    assert_eq!(
        sent[0],
        json!({ "type": "connection_init", "payload": { "token": TOKEN } })
    );
    assert_eq!(
        sent[1],
        json!({
            "id": "1",
            "type": "subscribe",
            "payload": { "query": PRICES_QUERY, "operationName": "OnPrice" },
        })
    );

    // AC-05.e: three `next` rows in order.
    let after = live
        .rows_until(3, |m| is_event(m, MessageDir::Received, "next"))
        .await;
    let all: Vec<SessionMessage> = before.iter().chain(&after).cloned().collect();
    let ack = find(&after, MessageDir::Received, "connection_ack");
    assert_eq!(ack.kind, MessageKind::Text);
    let subscribe = find(&all, MessageDir::Sent, "subscribe");
    assert_eq!(subscribe.kind, MessageKind::Text);
    assert_eq!(subscribe.op_id.as_deref(), Some("1"));
    let next: Vec<&SessionMessage> = (all.iter())
        .filter(|m| is_event(m, MessageDir::Received, "next"))
        .collect();
    assert_eq!(next.len(), 3, "{all:?}");
    for (i, m) in next.iter().enumerate() {
        assert_eq!(m.kind, MessageKind::Data, "{m:?}");
        assert_eq!(m.op_id.as_deref(), Some("1"), "{m:?}");
        assert_eq!(parsed(&m.preview), price(i as u64 + 1));
    }
    assert!(
        next.windows(2).all(|w| w[0].at_unix_us < w[1].at_unix_us),
        "{next:?}"
    );

    // AC-05.f: complete, then close 1000, `Closed {by: client}` within 1 s.
    let asked = Instant::now();
    live.handle.close(None, None).await.unwrap();
    let (events, by) = live.closed().await;
    assert!(
        asked.elapsed() <= Duration::from_secs(1),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(by, CloseBy::Client, "{events:?}");
    assert_eq!(closes(&server).await[0].0, 1000);
    let sent = frames(&server, 3).await;
    assert_eq!(
        sent.last().unwrap(),
        &json!({ "id": "1", "type": "complete" })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_g_server_complete_closes_by_server_without_reconnecting() {
    let server = gql();
    let mut live = open(named(&server.url(), "Once"), vec![], false).await;
    let (before, _) = live.opened().await;
    let (events, by) = live.closed().await;
    no_reconnecting(&events);
    assert_eq!(by, CloseBy::Server, "{events:?}");
    let all: Vec<SessionMessage> = before.into_iter().chain(rows(&events)).collect();
    let next = (all.iter())
        .filter(|m| is_event(m, MessageDir::Received, "next"))
        .count();
    assert_eq!(next, 1, "{all:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_h_server_ping_gets_a_pong() {
    let server = graphql_ws::spawn(GqlOptions {
        server_ping: true,
        ..GqlOptions::default()
    });
    let mut live = open(prices(&server.url()), vec![], false).await;
    let (before, _) = live.opened().await;
    let pong = |m: &SessionMessage| is_event(m, MessageDir::Sent, "pong");
    let mut all = before.clone();
    if !before.iter().any(pong) {
        all.extend(live.rows_until(1, pong).await);
    }
    let ping = find(&all, MessageDir::Received, "ping");
    assert_eq!(ping.kind, MessageKind::Ping);
    let pong = find(&all, MessageDir::Sent, "pong");
    assert_eq!(pong.kind, MessageKind::Pong);
    let pong_frame = json!({ "type": "pong" });
    let sent = eventually(
        || server.frames(),
        |f| {
            f.iter()
                .any(|t| serde_json::from_str::<Value>(t).ok().as_ref() == Some(&pong_frame))
        },
    )
    .await;
    assert!(!sent.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_i_send_on_an_open_subscription_is_unsupported() {
    let server = gql();
    let mut live = open(prices(&server.url()), vec![], false).await;
    live.opened().await;
    let message = OutgoingMessage {
        format: MessageFormat::Text,
        text: "hi".into(),
    };
    let e = live.handle.send(message).await.unwrap_err();
    assert_eq!(e.code(), "session.cmd_unsupported");
    assert_eq!(e.args().get("cmd").map(String::as_str), Some("send"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_post_response_script_is_skipped_with_a_warning_on_open() {
    let server = gql();
    let mut r = prices(&server.url());
    r.scripts = both("", "pm.environment.set('post_ran', '1');");
    let mut live = open(r, vec![], true).await;
    let (_, handshake) = live.opened().await;
    assert!(
        (handshake.warnings.iter()).any(|w| w.code == "session.post_skipped"),
        "{:?}",
        handshake.warnings
    );
}

// ---------------------------------------------------------------- legacy graphql-ws

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_c_d_legacy_server_gets_start_streams_data_and_stop_on_close() {
    let server = accepting(vec!["graphql-ws"]);
    let mut live = open(prices(&server.url()), vec![], false).await;

    // AC-06.b
    let (before, handshake) = live.opened().await;
    assert_eq!(handshake.subprotocol.as_deref(), Some("graphql-ws"));
    let sent = frames(&server, 2).await;
    assert_eq!(sent[0]["type"], "connection_init");
    assert_eq!(sent[0]["payload"], json!({ "token": TOKEN }));
    assert_eq!(
        sent[1],
        json!({
            "id": "1",
            "type": "start",
            "payload": { "query": PRICES_QUERY, "operationName": "OnPrice" },
        })
    );

    // AC-06.c
    let after = live
        .rows_until(3, |m| is_event(m, MessageDir::Received, "data"))
        .await;
    let all: Vec<SessionMessage> = before.iter().chain(&after).cloned().collect();
    let data: Vec<&SessionMessage> = (all.iter())
        .filter(|m| is_event(m, MessageDir::Received, "data"))
        .collect();
    for (i, m) in data.iter().enumerate() {
        assert_eq!(m.kind, MessageKind::Data, "{m:?}");
        assert_eq!(m.op_id.as_deref(), Some("1"), "{m:?}");
        assert_eq!(parsed(&m.preview), price(i as u64 + 1));
    }
    let ka = find(&all, MessageDir::Received, "ka");
    assert_eq!(ka.kind, MessageKind::Ping);

    // AC-06.d
    live.handle.close(None, None).await.unwrap();
    let (events, by) = live.closed().await;
    assert_eq!(by, CloseBy::Client, "{events:?}");
    assert_eq!(closes(&server).await[0].0, 1000);
    let sent = frames(&server, 3).await;
    assert_eq!(sent.last().unwrap(), &json!({ "id": "1", "type": "stop" }));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_no_subprotocol_in_the_101_speaks_graphql_transport_ws() {
    let server = accepting(vec![]);
    let mut live = open(prices(&server.url()), vec![], false).await;
    live.opened().await;
    let sent = frames(&server, 2).await;
    assert_eq!(sent[0]["type"], "connection_init");
    assert_eq!(sent[1]["type"], "subscribe");
    assert_eq!(sent[1]["id"], "1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_legacy_connection_error_is_subscription_error() {
    let server = gql();
    let r = prices_legacy(&server.url());
    let mut live = open(r, vec![var("token", "bad")], false).await;
    let (events, by) = live.closed().await;
    no_reconnecting(&events);
    let e = error_of(&by);
    assert_eq!(e.code, "graphql.subscription_error");
    assert_eq!(detail(e, "message"), Some("Forbidden"));
}

// ---------------------------------------------------------------- refusals and errors

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_modern_bad_token_is_rejected_with_the_close_code() {
    let server = gql();
    let mut live = open(prices(&server.url()), vec![var("token", "bad")], false).await;
    let (events, by) = live.closed().await;
    no_reconnecting(&events);
    let e = error_of(&by);
    assert_eq!(e.code, "graphql.subscription_rejected");
    assert_eq!(detail(e, "code"), Some("4403"));
    assert_eq!(detail(e, "reason"), Some("Forbidden"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_no_ack_times_out_after_ten_seconds() {
    let server = graphql_ws::spawn(GqlOptions {
        no_ack: true,
        ..GqlOptions::default()
    });
    let mut live = open(prices(&server.url()), vec![], false).await;
    live.until(WAIT, |e| match e {
        SessionEvent::Message(m) if is_event(m, MessageDir::Sent, "connection_init") => Some(()),
        _ => None,
    })
    .await;
    let init = Instant::now();
    let (events, by) = live.closed_within(Duration::from_secs(12)).await;
    let waited = init.elapsed();
    assert!(
        waited >= Duration::from_millis(9_900) && waited <= Duration::from_millis(11_000),
        "{waited:?}"
    );
    no_reconnecting(&events);
    let e = error_of(&by);
    assert_eq!(e.code, "graphql.ack_timeout");
    assert_eq!(detail(e, "ms"), Some("10000"));
    assert!(!closes(&server).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_operation_error_logs_the_frame_then_closes_with_subscription_error() {
    let server = gql();
    let mut live = open(named(&server.url(), "Boom"), vec![], false).await;
    let (events, by) = live.closed().await;
    no_reconnecting(&events);
    find(&rows(&events), MessageDir::Received, "error");
    let e = error_of(&by);
    assert_eq!(e.code, "graphql.subscription_error");
    assert_eq!(detail(e, "message"), Some("boom"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_empty_init_payload_sends_a_bare_connection_init() {
    let server = gql();
    let mut r = prices(&server.url());
    gql_ws(&mut r).init_payload = String::new();
    let _live = open(r, vec![], false).await;
    assert_eq!(
        raw_frames(&server, 1).await[0],
        r#"{"type":"connection_init"}"#
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_killed_server_closes_by_error_without_reconnecting() {
    let server = gql();
    let mut live = open(prices(&server.url()), vec![], false).await;
    live.opened().await;
    live.rows_until(1, |m| is_event(m, MessageDir::Received, "next"))
        .await;
    server.kill();
    let killed = Instant::now();
    let window = Duration::from_secs(2);
    let mut events = Vec::new();
    while let Some(left) = window.checked_sub(killed.elapsed()) {
        match tokio::time::timeout(left, live.rx.recv()).await {
            Ok(Some(event)) => events.push(event),
            Ok(None) | Err(_) => break,
        }
    }
    no_reconnecting(&events);
    let by = (events.iter())
        .find_map(|e| match e {
            SessionEvent::Closed { by, .. } => Some(by),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no Closed within 2 s: {events:?}"));
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
}
