//! SSE sessions: event stream, reconnect with Last-Event-ID.
//!
//! The server is a raw TCP server recording every request (method, target, headers,
//! body) and when each connection was accepted and ended; per path:
//! - `/sse/prices`: 1st connection: comment `keep-alive`, event `price` id `1`, then
//!   `retry: 200`, event `message` id `2` data `a\nb` (CR line ends) and an unfinished
//!   `data: tail` before EOF; 2nd: `data: resumed`; later ones answer 204.
//! - `/sse/once`: one `data: one` event then EOF (no `retry`).
//! - `/sse/reset`: 1st connection: `retry: 50`, event `a` id `1`; 2nd: event `b` without
//!   `id`; 3rd: event `c` with an empty `id`; later ones answer 204. Each ends in EOF.
//! - `/sse/huge`: one `data:` line one byte over the event cap, never ended.
//! - `/sse/html`: 200 `text/html`; `/sse/500`: 500; other paths 404.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, EngineError, EngineShared, SessionHandle};
use sendrook_http::sse::MAX_EVENT_BYTES;
use sendrook_model::{
    Body, CloseBy, Extra, Id, Item, MessageDir, MessageFormat, MessageKind, OutgoingMessage,
    RawLang, RealtimeSpec, Request, RequestKind, SendContext, SessionEvent, SessionHandshake,
    SessionMessage, Workspace,
};
use sendrook_script::Limits;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::support::{Fx, collection, err_of, find_req_file, request, store, team_options};

pub(crate) const WAIT: Duration = Duration::from_secs(10);

// ---------------------------------------------------------------- server

/// One request as the server read it.
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub accepted: Instant,
    pub ended: Option<Instant>,
}

impl Hit {
    pub fn values(&self, name: &str) -> Vec<String> {
        (self.headers.iter())
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }
}

#[derive(Default)]
struct State {
    hits: Mutex<Vec<Hit>>,
    prices: AtomicUsize,
    resets: AtomicUsize,
}

#[derive(Clone)]
pub(crate) struct SseServer {
    pub host: String,
    state: Arc<State>,
}

impl SseServer {
    /// Requests on `path`, in arrival order.
    pub fn on(&self, path: &str) -> Vec<Hit> {
        (self.state.hits.lock().unwrap().iter())
            .filter(|h| h.path() == path)
            .cloned()
            .collect()
    }
}

const STREAM_HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";

async fn read_head(s: &mut TcpStream) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        match s.read(&mut chunk).await {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let len: usize = (headers.iter())
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[end + 4..].to_vec();
    while body.len() < len {
        match s.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    Some((method, target, headers, body))
}

async fn w(s: &mut TcpStream, b: &[u8]) {
    let _ = s.write_all(b).await;
    let _ = s.flush().await;
}

async fn conn(mut s: TcpStream, state: Arc<State>) {
    let accepted = Instant::now();
    let Some((method, target, headers, body)) = read_head(&mut s).await else {
        return;
    };
    let hit = Hit {
        method,
        target,
        headers,
        body,
        accepted,
        ended: None,
    };
    let path = hit.path().to_owned();
    let index = {
        let mut hits = state.hits.lock().unwrap();
        hits.push(hit);
        hits.len() - 1
    };
    match path.as_str() {
        "/sse/prices" => match state.prices.fetch_add(1, Ordering::SeqCst) {
            0 => {
                w(&mut s, STREAM_HEAD.as_bytes()).await;
                w(&mut s, "\u{FEFF}: keep-alive\r\n".as_bytes()).await;
                w(
                    &mut s,
                    b"event: price\nid: 1\ndata: {\"symbol\":\"BTC\",\"value\":1}\n\n",
                )
                .await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                w(&mut s, b"retry: 200\r\n\r\n").await;
                w(&mut s, b"id: 2\rdata: a\rdata: b\r\r").await;
                w(&mut s, b"data: tail").await;
            }
            1 => {
                w(&mut s, STREAM_HEAD.as_bytes()).await;
                w(&mut s, b"data: resumed\n\n").await;
            }
            _ => w(&mut s, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await,
        },
        "/sse/once" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            w(&mut s, b"data: one\n\n").await;
        }
        "/sse/reset" => {
            let body: &[u8] = match state.resets.fetch_add(1, Ordering::SeqCst) {
                0 => b"retry: 50\n\nid: 1\ndata: a\n\n",
                1 => b"data: b\n\n",
                2 => b"id:\ndata: c\n\n",
                _ => b"",
            };
            if body.is_empty() {
                w(&mut s, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await;
            } else {
                w(&mut s, STREAM_HEAD.as_bytes()).await;
                w(&mut s, body).await;
            }
        }
        "/sse/huge" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            let mut line = b"data: ".to_vec();
            line.resize(MAX_EVENT_BYTES + 1, b'a');
            w(&mut s, &line).await;
        }
        "/sse/html" => {
            w(
                &mut s,
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 9\r\nConnection: close\r\n\r\n<p>no</p>",
            )
            .await
        }
        "/sse/500" => {
            w(
                &mut s,
                b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
        }
        _ => {
            w(
                &mut s,
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
        }
    }
    let _ = s.shutdown().await;
    state.hits.lock().unwrap()[index].ended = Some(Instant::now());
}

pub(crate) async fn sse_server() -> SseServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let state = Arc::new(State::default());
    let st = state.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(conn(tcp, st.clone()));
        }
    });
    SseServer { host, state }
}

// ---------------------------------------------------------------- fixture

/// `Live prices`: kind `sse`, `GET http://<host><path>`.
pub(crate) fn live_prices(host: &str, path: &str) -> Request {
    let mut r = request("Live prices", "GET", &format!("http://{host}{path}"));
    r.kind = RequestKind::Sse;
    r
}

/// An engine with a data folder (history on) holding `ws`.
pub(crate) async fn open_fx(ws: &Workspace) -> (Fx, TempDir) {
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store(), data.path(), Limits::default());
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    (Fx::open_on(ws, engine).await, data)
}

struct Sse {
    fx: Fx,
    _data: TempDir,
    server: SseServer,
    id: Id,
}

/// Collection `Protocols` with `Live prices` on `path`, edited by `edit`.
async fn sse_fx(path: &str, edit: impl FnOnce(&mut Request)) -> Sse {
    let server = sse_server().await;
    let mut r = live_prices(&server.host, path);
    edit(&mut r);
    let id = r.id;
    let ws = crate::support::workspace(vec![collection("Protocols", vec![Item::Request(r)])]);
    let (fx, data) = open_fx(&ws).await;
    Sse {
        fx,
        _data: data,
        server,
        id,
    }
}

impl Sse {
    async fn try_open(
        &self,
    ) -> (
        Result<SessionHandle, EngineError>,
        mpsc::Receiver<SessionEvent>,
        CancellationToken,
    ) {
        open_in(&self.fx, "t", self.id).await
    }

    async fn open(
        &self,
    ) -> (
        SessionHandle,
        mpsc::Receiver<SessionEvent>,
        CancellationToken,
    ) {
        let (r, rx, cancel) = self.try_open().await;
        match r {
            Ok(h) => (h, rx, cancel),
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        }
    }
}

pub(crate) async fn open_in(
    fx: &Fx,
    tab: &str,
    id: Id,
) -> (
    Result<SessionHandle, EngineError>,
    mpsc::Receiver<SessionEvent>,
    CancellationToken,
) {
    let (tx, rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let r = (fx.engine)
        .open_session(tab, id, SendContext::default(), tx, cancel.clone())
        .await;
    (r, rx, cancel)
}

// ---------------------------------------------------------------- events

pub(crate) async fn next(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionEvent {
    tokio::time::timeout(WAIT, rx.recv())
        .await
        .expect("no session event in time")
        .expect("events channel closed")
}

/// Events up to and including the first one `stop` accepts.
pub(crate) async fn until(
    rx: &mut mpsc::Receiver<SessionEvent>,
    stop: impl Fn(&SessionEvent) -> bool,
) -> Vec<SessionEvent> {
    let mut seen = Vec::new();
    loop {
        let e = next(rx).await;
        let done = stop(&e);
        seen.push(e);
        if done {
            return seen;
        }
    }
}

pub(crate) fn is_closed(e: &SessionEvent) -> bool {
    matches!(e, SessionEvent::Closed { .. })
}

fn is_reconnecting(e: &SessionEvent) -> bool {
    matches!(e, SessionEvent::Reconnecting { .. })
}

pub(crate) fn closed_by(events: &[SessionEvent]) -> CloseBy {
    (events.iter())
        .find_map(|e| match e {
            SessionEvent::Closed { by, .. } => Some(by.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no Closed in {events:?}"))
}

pub(crate) fn messages(events: &[SessionEvent]) -> Vec<SessionMessage> {
    (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

fn received(events: &[SessionEvent]) -> Vec<SessionMessage> {
    (messages(events).into_iter())
        .filter(|m| m.dir == MessageDir::Received)
        .collect()
}

fn reconnects(events: &[SessionEvent]) -> Vec<(u32, u64)> {
    (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Reconnecting { attempt, delay_ms } => Some((*attempt, *delay_ms)),
            _ => None,
        })
        .collect()
}

fn handshake(events: &[SessionEvent]) -> SessionHandshake {
    (events.iter())
        .find_map(|e| match e {
            SessionEvent::Open { handshake } => Some(handshake.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no Open in {events:?}"))
}

/// The whole `/sse/prices` session: every event up to `Closed`.
async fn prices_session(s: &Sse) -> Vec<SessionEvent> {
    let (_h, mut rx, _cancel) = s.open().await;
    until(&mut rx, is_closed).await
}

// ---------------------------------------------------------------- AC-12

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_comment_then_price_event_with_name_and_id() {
    let s = sse_fx("/sse/prices", |_| {}).await;
    let events = prices_session(&s).await;
    assert_eq!(handshake(&events).status, 200);
    let got = received(&events);
    assert!(got.len() >= 2, "{got:?}");
    assert_eq!(
        (got[0].kind, got[0].preview.as_str()),
        (MessageKind::Comment, "keep-alive")
    );
    let price = &got[1];
    assert_eq!(price.kind, MessageKind::Event);
    assert_eq!(price.sse_event.as_deref(), Some("price"));
    assert_eq!(price.sse_id.as_deref(), Some("1"));
    assert_eq!(price.preview, "{\"symbol\":\"BTC\",\"value\":1}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_default_event_name_multiline_data_and_unfinished_event_dropped() {
    let s = sse_fx("/sse/prices", |_| {}).await;
    let (_h, mut rx, _cancel) = s.open().await;
    let first = until(&mut rx, is_reconnecting).await;
    let events: Vec<_> = (received(&first).into_iter())
        .filter(|m| m.kind == MessageKind::Event)
        .collect();
    assert_eq!(events.len(), 2, "{events:?}");
    let m = &events[1];
    assert_eq!(m.sse_event.as_deref(), Some("message"));
    assert_eq!(m.sse_id.as_deref(), Some("2"));
    assert_eq!(m.preview, "a\nb");
    let rest = until(&mut rx, is_closed).await;
    let all: Vec<_> = first.into_iter().chain(rest).collect();
    assert!(
        !messages(&all).iter().any(|m| m.preview.contains("tail")),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_eof_waits_server_retry_then_resumes_with_last_event_id() {
    let s = sse_fx("/sse/prices", |_| {}).await;
    let (_h, mut rx, _cancel) = s.open().await;
    let first = until(&mut rx, is_reconnecting).await;
    assert!(!first.iter().any(is_closed), "{first:?}");
    assert_eq!(
        first.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 200
        })
    );
    let rest = until(&mut rx, is_closed).await;
    let ms = messages(&rest);
    let info =
        (ms.iter()).position(|m| (m.dir, m.kind) == (MessageDir::Info, MessageKind::Reconnect));
    let resumed = (ms.iter()).position(|m| m.kind == MessageKind::Event && m.preview == "resumed");
    let (Some(info), Some(resumed)) = (info, resumed) else {
        panic!("no info reconnect or resumed event in {rest:?}")
    };
    assert!(info < resumed, "{ms:?}");

    let hits = s.server.on("/sse/prices");
    assert!(hits.len() >= 2, "{hits:?}");
    assert_eq!(hits[1].values("last-event-id"), ["2"]);
    // The engine waited the announced retry before connecting again.
    let gap = hits[1].accepted - hits[0].ended.expect("first connection still open");
    assert!(
        gap >= Duration::from_millis(150),
        "reconnected after {gap:?}"
    );
    // Every wait uses the latest retry the server sent.
    let all: Vec<_> = first.into_iter().chain(rest).collect();
    assert!(
        reconnects(&all).iter().all(|(_, delay)| *delay == 200),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_the_last_event_id_carries_over_until_an_empty_id_clears_it() {
    let s = sse_fx("/sse/reset", |_| {}).await;
    let (_h, mut rx, _cancel) = s.open().await;
    let events = until(&mut rx, is_closed).await;
    let ids: Vec<Option<String>> = (received(&events).into_iter()).map(|m| m.sse_id).collect();
    let one = Some("1".to_owned());
    assert_eq!(ids, [one.clone(), one, None], "{events:?}");
    let sent: Vec<Vec<String>> = (s.server.on("/sse/reset").iter())
        .map(|h| h.values("Last-Event-ID"))
        .collect();
    assert_eq!(sent, [vec![], vec!["1"], vec!["1"], vec![]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_event_over_the_cap_closes_with_sse_event_too_large() {
    // Reconnect off: without the cap the stream would only end at EOF.
    let s = sse_fx("/sse/huge", |r| {
        r.realtime = Some(RealtimeSpec {
            reconnect: Some(false),
            ..RealtimeSpec::default()
        });
    })
    .await;
    let events = prices_session(&s).await;
    let CloseBy::Error { error } = closed_by(&events) else {
        panic!("{events:?}");
    };
    assert_eq!(error.code, "sse.event_too_large");
    assert_eq!(
        error.detail.get("max").map(String::as_str),
        Some(MAX_EVENT_BYTES.to_string().as_str())
    );
    assert_eq!(s.server.on("/sse/huge").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_logged_row_has_a_seq_even_when_the_tab_is_refused_or_forgotten() {
    let s = sse_fx("/sse/html", |_| {}).await;
    let events = prices_session(&s).await;
    let ms = messages(&events);
    assert!(
        ms.iter().any(|m| m.kind == MessageKind::Close),
        "{events:?}"
    );
    assert!(ms.iter().all(|m| m.seq > 0), "{ms:?}");

    let s = sse_fx("/sse/once", |_| {}).await;
    let (_h, mut rx, _cancel) = s.open().await;
    let mut events = until(&mut rx, is_reconnecting).await;
    s.fx.engine.forget_session("t");
    events.extend(until(&mut rx, is_closed).await);
    while let Ok(Some(e)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
        events.push(e);
    }
    let ms = messages(&events);
    assert!(ms.iter().all(|m| m.seq > 0), "{ms:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_204_closes_by_server_without_reconnecting() {
    let s = sse_fx("/sse/prices", |_| {}).await;
    let events = prices_session(&s).await;
    assert_eq!(closed_by(&events), CloseBy::Server);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(s.server.on("/sse/prices").len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_without_server_retry_the_delay_is_3000_ms() {
    let s = sse_fx("/sse/once", |_| {}).await;
    let (_h, mut rx, cancel) = s.open().await;
    let events = until(&mut rx, is_reconnecting).await;
    assert_eq!(
        events.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 3000
        })
    );
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(s.server.on("/sse/once").len(), 1, "reconnected too early");
    cancel.cancel();
    let events = until(&mut rx, is_closed).await;
    assert_eq!(closed_by(&events), CloseBy::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_f_html_or_500_closes_with_sse_bad_response_and_no_retry() {
    for (path, status, content_type) in [
        ("/sse/html", "200", Some("text/html")),
        ("/sse/500", "500", None),
    ] {
        let s = sse_fx(path, |_| {}).await;
        let (_h, mut rx, _cancel) = s.open().await;
        let events = until(&mut rx, is_closed).await;
        let CloseBy::Error { error } = closed_by(&events) else {
            panic!("{path}: {events:?}")
        };
        assert_eq!(error.code, "sse.bad_response", "{path}");
        assert_eq!(
            error.detail.get("status").map(String::as_str),
            Some(status),
            "{path}"
        );
        if let Some(ct) = content_type {
            assert_eq!(
                error.detail.get("content_type").map(String::as_str),
                Some(ct)
            );
        }
        assert!(!events.iter().any(is_reconnecting), "{events:?}");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(s.server.on(path).len(), 1, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_g_reconnect_off_closes_by_server_at_first_eof() {
    let s = sse_fx("/sse/prices", |r| {
        r.realtime = Some(RealtimeSpec {
            reconnect: Some(false),
            ..RealtimeSpec::default()
        })
    })
    .await;
    let events = prices_session(&s).await;
    assert!(!events.iter().any(is_reconnecting), "{events:?}");
    assert_eq!(closed_by(&events), CloseBy::Server);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.server.on("/sse/prices").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_h_send_on_an_sse_session_is_receive_only() {
    let s = sse_fx("/sse/once", |_| {}).await;
    let (h, _rx, cancel) = s.open().await;
    for format in [MessageFormat::Text, MessageFormat::Json] {
        let m = OutgoingMessage {
            format,
            text: "{}".into(),
        };
        assert_eq!(err_of(h.send(m).await).code(), "session.receive_only");
    }
    cancel.cancel();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_i_post_with_raw_body_in_file_goes_out_as_get_without_body() {
    let s = sse_fx("/sse/prices", |r| {
        r.method = "POST".into();
        r.body = Body::Raw {
            lang: RawLang::Text,
            text: "payload".into(),
            extra: Extra::new(),
        };
    })
    .await;
    let (_h, mut rx, cancel) = s.open().await;
    let events = until(
        &mut rx,
        |e| matches!(e, SessionEvent::Message(m) if m.kind == MessageKind::Event),
    )
    .await;
    assert_eq!(handshake(&events).sent.method, "GET");
    let hit = &s.server.on("/sse/prices")[0];
    assert_eq!(hit.method, "GET");
    assert!(hit.body.is_empty(), "{:?}", hit.body);
    assert!(
        hit.values("content-length").iter().all(|v| v == "0"),
        "{:?}",
        hit.headers
    );
    cancel.cancel();

    let saved = s.fx.engine.request(s.id).await.unwrap().request;
    assert_eq!(saved.method, "POST");
    assert!(
        matches!(&saved.body, Body::Raw { text, .. } if text == "payload"),
        "{:?}",
        saved.body
    );
    let file = find_req_file(s.fx.root(), "Live prices").expect("no Live prices file");
    let yaml = std::fs::read_to_string(file).unwrap();
    assert!(yaml.lines().any(|l| l == "method: POST"), "{yaml}");
    assert!(yaml.contains("payload"), "{yaml}");
}
