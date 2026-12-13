//! WebSocket sessions: handshake, messages, close, reconnect, message log.
//!
//! The server is a local tokio-tungstenite server recording every handshake head and
//! every text/binary/close frame it reads; per path: `/ws/chat` echoes (text
//! `{"type":"close-4000"}` closes 4000 `bye`, `{"type":"burst"}` sends `m1`,`m2`,`m3`,
//! `{"type":"flood","count":n,"bytes":b}` sends `n` texts of `b` bytes), `/ws/big` sends
//! one 17 MiB message, `/ws/drop` drops TCP without a close frame after 200 ms; other
//! paths answer 404. Proxies are the recording proxy of the shared fixtures.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use sendrook_engine::{CancellationToken, EngineError, EngineShared, SessionHandle};
use sendrook_model::{
    CloseBy, CookieRow, Id, Item, KeyValue, MessageDir, MessageFormat, MessageKind,
    NetworkSettings, OutgoingMessage, ProxyMode, RealtimeSpec, Request, RequestKind, SavedMessage,
    SecretScope, SendContext, SessionEvent, SessionHandshake, SessionMessage, TrustDecision,
    UntrustedScripts, Variable,
};
use sendrook_script::Limits;
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as WsRequest, Response as WsResponse,
};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

use crate::support::{
    Fx, bearer, both, collection, console, dump, environment, err_of, find_req_file, proxy,
    request, secret_var, store, team_options, var, var_prompt, workspace,
};

const TOKEN: &str = "tok-ws-7f3a";
const WAIT: Duration = Duration::from_secs(10);
const MIB: usize = 1024 * 1024;

// ---------------------------------------------------------------- server

/// One handshake head as the server read it.
#[derive(Debug, Clone)]
struct Head {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl Head {
    fn values(&self, name: &str) -> Vec<String> {
        (self.headers.iter())
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }
}

#[derive(Debug, Default)]
struct WsLog {
    heads: Vec<Head>,
    /// Text, binary and close frames the server read, all connections.
    frames: Vec<WsMessage>,
}

type Log = Arc<Mutex<WsLog>>;

/// `127.0.0.1:<port>` of the recording WebSocket server.
async fn ws_server() -> (String, Log) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let log: Log = Arc::default();
    let hits = log.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(serve(tcp, hits.clone()));
        }
    });
    (host, log)
}

async fn serve(tcp: tokio::net::TcpStream, log: Log) {
    let path: Arc<Mutex<String>> = Arc::default();
    let (seen, rec) = (path.clone(), log.clone());
    // The callback type is tungstenite's.
    #[allow(clippy::result_large_err)]
    let callback =
        move |req: &WsRequest, mut resp: WsResponse| -> Result<WsResponse, ErrorResponse> {
            rec.lock().unwrap().heads.push(Head {
                method: req.method().to_string(),
                target: req.uri().to_string(),
                headers: (req.headers().iter())
                    .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
                    .collect(),
            });
            let p = req.uri().path().to_owned();
            *seen.lock().unwrap() = p.clone();
            if !["/ws/chat", "/ws/big", "/ws/drop"].contains(&p.as_str()) {
                let mut e = ErrorResponse::new(None);
                *e.status_mut() = StatusCode::NOT_FOUND;
                return Err(e);
            }
            let offered = (req.headers().get_all("sec-websocket-protocol").iter())
                .filter_map(|v| v.to_str().ok())
                .flat_map(|v| v.split(','))
                .any(|p| p.trim() == "chat.v2");
            if offered {
                resp.headers_mut().insert(
                    "sec-websocket-protocol",
                    HeaderValue::from_static("chat.v2"),
                );
            }
            Ok(resp)
        };
    let Ok(ws) = tokio_tungstenite::accept_hdr_async(tcp, callback).await else {
        return;
    };
    let path = path.lock().unwrap().clone();
    if path == "/ws/drop" {
        tokio::time::sleep(Duration::from_millis(200)).await;
        drop(ws);
        return;
    }
    let (mut sink, mut stream) = ws.split();
    let (out, mut outbox) = mpsc::unbounded_channel::<WsMessage>();
    tokio::spawn(async move {
        while let Some(m) = outbox.recv().await {
            if sink.send(m).await.is_err() {
                break;
            }
        }
    });
    if path == "/ws/big" {
        let _ = out.send(WsMessage::text("x".repeat(17 * MIB)));
    }
    while let Some(Ok(m)) = stream.next().await {
        match &m {
            WsMessage::Text(t) => {
                log.lock().unwrap().frames.push(m.clone());
                let text = t.as_str();
                let cmd: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
                match cmd["type"].as_str() {
                    Some("close-4000") => {
                        let _ = out.send(WsMessage::Close(Some(CloseFrame {
                            code: 4000.into(),
                            reason: "bye".into(),
                        })));
                    }
                    Some("burst") => {
                        for m in ["m1", "m2", "m3"] {
                            let _ = out.send(WsMessage::text(m));
                        }
                    }
                    Some("flood") => {
                        let n = cmd["count"].as_u64().unwrap();
                        let b = cmd["bytes"].as_u64().unwrap() as usize;
                        for _ in 0..n {
                            let _ = out.send(WsMessage::text("y".repeat(b)));
                        }
                    }
                    _ => {
                        let _ = out.send(m.clone());
                    }
                }
            }
            WsMessage::Binary(_) => {
                log.lock().unwrap().frames.push(m.clone());
                let _ = out.send(m.clone());
            }
            WsMessage::Close(_) => log.lock().unwrap().frames.push(m.clone()),
            _ => {}
        }
    }
}

/// `127.0.0.1:<port>` of a server whose first connection completes the handshake
/// (choosing `chat.v2`) and drops TCP without a close frame after 200 ms; every later
/// connection is dropped before the handshake.
async fn flaky_server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        let mut first = true;
        while let Ok((tcp, _)) = listener.accept().await {
            if !std::mem::take(&mut first) {
                drop(tcp);
                continue;
            }
            tokio::spawn(async move {
                #[allow(clippy::result_large_err)]
                let callback =
                    |_: &WsRequest, mut resp: WsResponse| -> Result<WsResponse, ErrorResponse> {
                        resp.headers_mut().insert(
                            "sec-websocket-protocol",
                            HeaderValue::from_static("chat.v2"),
                        );
                        Ok(resp)
                    };
                if let Ok(ws) = tokio_tungstenite::accept_hdr_async(tcp, callback).await {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    drop(ws);
                }
            });
        }
    });
    host
}

// ---------------------------------------------------------------- fixture

/// Collection `Protocols` (Bearer `{{token}}`, header `X-Team: core`) with `Chat stream`
/// (`ws://{{chatHost}}/ws/chat?room=ops`, `Sec-WebSocket-Protocol: chat.v2`,
/// `X-Trace: t1`), `Countries` (graphql) and `Plain` (http); environment `Local`
/// selected (`chatHost`, secret `token`); cookie `sid=c-1` for `127.0.0.1` in the jar.
struct Chat {
    fx: Fx,
    _data: TempDir,
    log: Log,
    host: String,
    chat: Id,
    countries: Id,
    plain: Id,
}

async fn chat_fx(
    edit: impl FnOnce(&mut Request, &mut Vec<Variable>),
    network: Option<NetworkSettings>,
) -> Chat {
    let (host, log) = ws_server().await;
    let mut chat = request("Chat stream", "GET", "ws://{{chatHost}}/ws/chat?room=ops");
    chat.kind = RequestKind::Websocket;
    chat.headers = vec![
        KeyValue::new("Sec-WebSocket-Protocol", "chat.v2"),
        KeyValue::new("X-Trace", "t1"),
    ];
    chat.realtime = Some(RealtimeSpec {
        messages: vec![SavedMessage {
            name: "ping".into(),
            format: MessageFormat::Json,
            text: r#"{"type":"ping"}"#.into(),
        }],
        ..RealtimeSpec::default()
    });
    let mut vars = vec![var("chatHost", &host), secret_var("token")];
    edit(&mut chat, &mut vars);
    let mut countries = request("Countries", "POST", "http://{{chatHost}}/graphql");
    countries.kind = RequestKind::Graphql;
    let plain = request("Plain", "GET", "http://{{chatHost}}/plain");
    let ids = (chat.id, countries.id, plain.id);
    let mut c = collection(
        "Protocols",
        vec![
            Item::Request(chat),
            Item::Request(countries),
            Item::Request(plain),
        ],
    );
    c.auth = bearer("{{token}}");
    c.headers = vec![KeyValue::new("X-Team", "core")];
    let mut ws = workspace(vec![c]);
    let env = environment("Local", vars);
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let mut options = team_options(&store, data.path(), Limits::default());
    options.network = network;
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    fx.engine
        .secret_set(
            SecretScope::Environment { id: local },
            "token".into(),
            TOKEN.into(),
        )
        .await
        .unwrap();
    let rev = fx.engine.cookies_list().await.unwrap().revision;
    fx.engine
        .cookie_set(
            CookieRow {
                domain: "127.0.0.1".into(),
                path: "/".into(),
                name: "sid".into(),
                value: "c-1".into(),
                expires: None,
                secure: false,
                http_only: false,
                same_site: None,
                host_only: true,
                persistent: false,
            },
            rev,
        )
        .await
        .unwrap();
    Chat {
        fx,
        _data: data,
        log,
        host,
        chat: ids.0,
        countries: ids.1,
        plain: ids.2,
    }
}

async fn chat() -> Chat {
    chat_fx(|_, _| {}, None).await
}

/// `Chat stream` pointed at `path` of the server.
fn at_path(r: &mut Request, path: &str) {
    r.url = format!("ws://{{{{chatHost}}}}{path}");
}

impl Chat {
    fn heads(&self) -> Vec<Head> {
        self.log.lock().unwrap().heads.clone()
    }

    fn frames(&self) -> Vec<WsMessage> {
        self.log.lock().unwrap().frames.clone()
    }

    /// Close codes the server read.
    fn close_codes(&self) -> Vec<u16> {
        (self.frames().into_iter())
            .filter_map(|m| match m {
                WsMessage::Close(Some(f)) => Some(u16::from(f.code)),
                _ => None,
            })
            .collect()
    }

    async fn try_open(
        &self,
        tab: &str,
        id: Id,
        ctx: SendContext,
        capacity: usize,
    ) -> (
        Result<SessionHandle, EngineError>,
        mpsc::Receiver<SessionEvent>,
        CancellationToken,
    ) {
        let (tx, rx) = mpsc::channel(capacity);
        let cancel = CancellationToken::new();
        let r = (self.fx.engine)
            .open_session(tab, id, ctx, tx, cancel.clone())
            .await;
        (r, rx, cancel)
    }

    /// Opens `Chat stream` in `tab`; checks and consumes `Open` + `Message {info, open}`.
    async fn open(
        &self,
        tab: &str,
    ) -> (
        SessionHandle,
        mpsc::Receiver<SessionEvent>,
        CancellationToken,
        SessionHandshake,
    ) {
        let (r, mut rx, cancel) = self
            .try_open(tab, self.chat, SendContext::default(), 64)
            .await;
        let handle = r.unwrap();
        let handshake = opened(&mut rx).await;
        (handle, rx, cancel, handshake)
    }
}

/// The first event is `Open`, the second `Message {dir: info, kind: open}`.
async fn opened(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionHandshake {
    let handshake = match next(rx).await {
        SessionEvent::Open { handshake } => handshake,
        other => panic!("first event {other:?}"),
    };
    let m = message(next(rx).await);
    assert_eq!(
        (m.dir, m.kind),
        (MessageDir::Info, MessageKind::Open),
        "{m:?}"
    );
    handshake
}

async fn next(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionEvent {
    tokio::time::timeout(WAIT, rx.recv())
        .await
        .expect("no session event in time")
        .expect("events channel closed")
}

fn message(e: SessionEvent) -> SessionMessage {
    match e {
        SessionEvent::Message(m) => m,
        other => panic!("expected a message, got {other:?}"),
    }
}

/// Events up to and including the first one `stop` accepts.
async fn until(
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

/// Events arriving until the channel closes or stays quiet for `quiet`.
async fn drain(rx: &mut mpsc::Receiver<SessionEvent>, quiet: Duration) -> Vec<SessionEvent> {
    let mut seen = Vec::new();
    while let Ok(Some(e)) = tokio::time::timeout(quiet, rx.recv()).await {
        seen.push(e);
    }
    seen
}

fn is_closed(e: &SessionEvent) -> bool {
    matches!(e, SessionEvent::Closed { .. })
}

fn closed(events: &[SessionEvent]) -> (Option<u16>, Option<String>, CloseBy) {
    (events.iter())
        .find_map(|e| match e {
            SessionEvent::Closed { code, reason, by } => Some((*code, reason.clone(), by.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no Closed in {events:?}"))
}

fn messages(events: &[SessionEvent]) -> Vec<SessionMessage> {
    (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// The next received data message (skips nothing else: asserts it is received).
async fn received(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionMessage {
    let m = message(next(rx).await);
    assert_eq!(m.dir, MessageDir::Received, "{m:?}");
    m
}

async fn sent(rx: &mut mpsc::Receiver<SessionEvent>) -> SessionMessage {
    let m = message(next(rx).await);
    assert_eq!(m.dir, MessageDir::Sent, "{m:?}");
    m
}

fn text(t: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Text,
        text: t.into(),
    }
}

fn json(t: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Json,
        text: t.into(),
    }
}

fn binary(t: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Binary,
        text: t.into(),
    }
}

fn arg(e: &EngineError, key: &str) -> Option<String> {
    e.args().get(key).cloned()
}

/// Polls `cond` for up to `WAIT`.
async fn eventually(what: &str, cond: impl Fn() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < WAIT, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn console_of(c: &Chat, id: Id) -> Vec<sendrook_model::ConsoleEntry> {
    (console(&c.fx.engine).into_iter())
        .filter(|e| e.request_id == id)
        .collect()
}

// ---------------------------------------------------------------- AC-10

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_open_then_info_open_with_101_subprotocol_and_wire_handshake() {
    let c = chat().await;
    let (_h, _rx, _cancel, handshake) = c.open("t").await;
    assert_eq!(handshake.status, 101);
    assert_eq!(handshake.subprotocol.as_deref(), Some("chat.v2"));
    let heads = c.heads();
    assert_eq!(heads.len(), 1, "{heads:?}");
    let head = &heads[0];
    assert_eq!(
        (head.method.as_str(), head.target.as_str()),
        ("GET", "/ws/chat?room=ops")
    );
    assert_eq!(handshake.sent.method, "GET");
    assert!(
        handshake.sent.url.ends_with("/ws/chat?room=ops"),
        "{}",
        handshake.sent.url
    );
    let key: Vec<_> = (handshake.sent.headers.iter())
        .filter(|h| h.name.eq_ignore_ascii_case("sec-websocket-key"))
        .map(|h| h.value.clone())
        .collect();
    assert_eq!(key, head.values("sec-websocket-key"));
    assert_eq!(key.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn open_info_row_previews_the_agreed_subprotocol_or_nothing() {
    for (offer, want) in [(true, "chat.v2"), (false, "")] {
        let c = chat_fx(
            |r, _| {
                if !offer {
                    r.headers.retain(|h| h.key != "Sec-WebSocket-Protocol");
                }
            },
            None,
        )
        .await;
        let (r, mut rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 64).await;
        let _handle = r.unwrap();
        assert!(matches!(next(&mut rx).await, SessionEvent::Open { .. }));
        let m = message(next(&mut rx).await);
        assert_eq!((m.dir, m.kind), (MessageDir::Info, MessageKind::Open));
        assert_eq!(m.preview, want, "offered {offer}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_session_through_a_manual_proxy_tunnels_with_connect() {
    let px = proxy(None);
    let network = NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_url: Some(px.url.clone()),
        no_proxy: String::new(),
        ..Default::default()
    };
    let c = chat_fx(|_, _| {}, Some(network)).await;
    let (_h, _rx, _cancel, handshake) = c.open("t").await;
    assert_eq!(handshake.status, 101);
    let log = px.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0].method, "CONNECT");
    assert_eq!(log[0].target, c.host);
    assert_eq!(c.heads().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_server_sees_secret_bearer_inherited_header_and_jar_cookie() {
    let c = chat().await;
    let _open = c.open("t").await;
    let head = c.heads()[0].clone();
    assert_eq!(head.values("authorization"), [format!("Bearer {TOKEN}")]);
    assert_eq!(head.values("x-team"), ["core"]);
    assert_eq!(head.values("x-trace"), ["t1"]);
    let cookie = head.values("cookie").join("; ");
    assert!(cookie.split("; ").any(|p| p == "sid=c-1"), "{cookie:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_pre_request_runs_post_response_is_skipped_with_warning() {
    let pre = "pm.request.headers.add({key:'X-Pre', value:'1'});";
    let pre = format!("{pre} pm.environment.set('pre_ran', '1');");
    let post =
        "console.log('post-ran'); pm.environment.set('post_ran', '1'); pm.test('post', () => {});";
    let c = chat_fx(|r, _| r.scripts = both(&pre, post), None).await;
    (c.fx.engine)
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    let (_h, _rx, _cancel, handshake) = c.open("t").await;
    assert_eq!(c.heads()[0].values("x-pre"), ["1"]);
    assert!(
        handshake
            .warnings
            .iter()
            .any(|d| d.code == "session.post_skipped"),
        "{:?}",
        handshake.warnings
    );
    let text = dump(&console(&c.fx.engine));
    assert!(!text.contains("post-ran"), "{text}");
    assert!(
        !text.contains("\"post\""),
        "a post-response test result: {text}"
    );
    // The variables the scripts wrote: the pre-request one (control), never the post one.
    let local = dump(&c.fx.engine.local_state().await.unwrap());
    assert!(local.contains("pre_ran"), "{local}");
    assert!(!local.contains("post_ran"), "{local}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_untrusted_workspace_with_script_fails_before_connecting() {
    let pre = "pm.request.headers.add({key:'X-Pre', value:'1'});";
    let c = chat_fx(|r, _| r.scripts = both(pre, ""), None).await;
    let ctx = SendContext {
        untrusted_scripts: UntrustedScripts::Ask,
        ..SendContext::default()
    };
    let (r, mut rx, _cancel) = c.try_open("t", c.chat, ctx, 64).await;
    assert_eq!(err_of(r).code(), "workspace.trust_required");
    assert!(rx.try_recv().is_err());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(c.heads().is_empty(), "{:?}", c.heads());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_http_and_graphql_kinds_are_refused_and_missing_prompt_fails() {
    let c = chat().await;
    for (id, kind) in [(c.plain, "http"), (c.countries, "graphql")] {
        let (r, mut rx, _cancel) = c.try_open("t", id, SendContext::default(), 64).await;
        let e = err_of(r);
        assert_eq!(e.code(), "send.kind_unsupported");
        assert_eq!(arg(&e, "kind").as_deref(), Some(kind));
        assert!(rx.try_recv().is_err());
    }

    let c = chat_fx(
        |r, vars| {
            r.headers.push(KeyValue::new("X-Otp", "{{otp}}"));
            vars.push(var_prompt("otp", "000"));
        },
        None,
    )
    .await;
    let (r, mut rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 64).await;
    assert_eq!(err_of(r).code(), "template.prompt_required");
    assert!(rx.try_recv().is_err());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(c.heads().is_empty(), "{:?}", c.heads());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_one_console_entry_per_handshake_none_per_message() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text("hi")).await.unwrap();
    sent(&mut rx).await;
    received(&mut rx).await;
    h.close(None, None).await.unwrap();
    until(&mut rx, is_closed).await;
    let entries = console_of(&c, c.chat);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(
        entries[0].sent.as_ref().map(|s| s.method.as_str()),
        Some("GET")
    );
    assert!(entries[0].error.is_none(), "{:?}", entries[0].error);

    let c = chat_fx(|r, _| at_path(r, "/ws/404"), None).await;
    let (r, mut rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 64).await;
    let e = err_of(r);
    assert_eq!(e.code(), "ws.handshake_failed");
    assert_eq!(arg(&e, "status").as_deref(), Some("404"));
    assert!(rx.try_recv().is_err());
    let entries = console_of(&c, c.chat);
    assert_eq!(entries.len(), 1, "{entries:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_g_cancel_closes_as_cancelled_within_a_second_without_console_error() {
    let c = chat().await;
    let (_h, mut rx, cancel, _) = c.open("t").await;
    let start = Instant::now();
    cancel.cancel();
    let events = tokio::time::timeout(Duration::from_secs(1), until(&mut rx, is_closed))
        .await
        .expect("no Closed within 1 s");
    assert!(start.elapsed() <= Duration::from_secs(1));
    assert_eq!(closed(&events).2, CloseBy::Cancelled);
    let entries = console_of(&c, c.chat);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].error.is_none(), "{:?}", entries[0].error);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_h_post_in_file_handshakes_with_get_and_file_keeps_post() {
    let c = chat_fx(|r, _| r.method = "POST".into(), None).await;
    let (_h, _rx, _cancel, handshake) = c.open("t").await;
    assert_eq!(handshake.sent.method, "GET");
    assert_eq!(c.heads()[0].method, "GET");
    let draft = c.fx.engine.request(c.chat).await.unwrap();
    assert_eq!(draft.request.method, "POST");
    let file = find_req_file(c.fx.root(), "Chat stream").expect("no Chat stream file");
    let yaml = std::fs::read_to_string(file).unwrap();
    assert!(yaml.lines().any(|l| l == "method: POST"), "{yaml}");
}

#[tokio::test(flavor = "multi_thread")]
async fn session_busy_when_the_tab_already_has_a_live_session() {
    let c = chat().await;
    let _open = c.open("t").await;
    let (r, _rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 64).await;
    assert_eq!(err_of(r).code(), "session.busy");
}

// ---------------------------------------------------------------- AC-11

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_text_is_sent_as_is_and_echo_follows_with_next_seq() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text("hi")).await.unwrap();
    let s = sent(&mut rx).await;
    assert_eq!((s.kind, s.size), (MessageKind::Text, 2));
    let r = received(&mut rx).await;
    assert_eq!((r.kind, r.preview.as_str()), (MessageKind::Text, "hi"));
    assert_eq!(r.seq, s.seq + 1);
    assert!(r.at_unix_us >= s.at_unix_us);
    eventually("server text", || {
        c.frames()
            .iter()
            .any(|m| matches!(m, WsMessage::Text(t) if t.as_str() == "hi"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_json_is_checked_before_sending() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    let join = r#"{"type":"join","room":"ops"}"#;
    h.send(json(join)).await.unwrap();
    let s = sent(&mut rx).await;
    assert_eq!((s.kind, s.size), (MessageKind::Text, 28));
    let r = received(&mut rx).await;
    assert_eq!(r.preview, join);

    let e = err_of(h.send(json("{")).await);
    assert_eq!(e.code(), "ws.json_invalid");
    assert_eq!(arg(&e, "line").as_deref(), Some("1"));
    assert_eq!(arg(&e, "column").as_deref(), Some("1"));
    h.send(text("after")).await.unwrap();
    let s = sent(&mut rx).await;
    assert_eq!(s.preview, "after", "an invalid JSON produced a message");
    assert_eq!(s.seq, r.seq + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_binary_is_base64_decoded_and_previewed_as_base64() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(binary("AAEC")).await.unwrap();
    let s = sent(&mut rx).await;
    assert_eq!(
        (s.kind, s.size, s.preview.as_str()),
        (MessageKind::Binary, 3, "AAEC")
    );
    let r = received(&mut rx).await;
    assert_eq!((r.kind, r.preview.as_str()), (MessageKind::Binary, "AAEC"));
    eventually("server binary", || {
        c.frames()
            .iter()
            .any(|m| matches!(m, WsMessage::Binary(b) if b.as_ref() == [0u8, 1, 2]))
    })
    .await;

    let e = err_of(h.send(binary("@@")).await);
    assert_eq!(e.code(), "ws.binary_invalid");
    assert!(
        tokio::time::timeout(Duration::from_millis(300), rx.recv())
            .await
            .is_err(),
        "an invalid binary produced an event"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_ping_interval_sends_logged_pings_and_logs_pongs() {
    let c = chat_fx(
        |r, _| r.realtime.as_mut().unwrap().ping_interval_s = Some(1),
        None,
    )
    .await;
    let (_h, mut rx, _cancel, _) = c.open("t").await;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2500);
    let mut events = Vec::new();
    while let Ok(Some(e)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        events.push(e);
    }
    let ms = messages(&events);
    let pings = (ms.iter())
        .filter(|m| (m.dir, m.kind) == (MessageDir::Sent, MessageKind::Ping))
        .count();
    let pongs = (ms.iter())
        .filter(|m| (m.dir, m.kind) == (MessageDir::Received, MessageKind::Pong))
        .count();
    assert!(pings >= 2, "{ms:?}");
    assert!(pongs >= 1, "{ms:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_disconnect_sends_1000_and_reserved_codes_are_refused() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    // Only 1000 and 3000–4999 may be sent.
    for code in [1005u16, 1006, 1015, 999, 1001, 2000, 2999, 5000] {
        let e = err_of(h.close(Some(code), None).await);
        assert_eq!(e.code(), "session.close_code_invalid");
        assert_eq!(arg(&e, "code"), Some(code.to_string()));
    }
    h.send(text("still")).await.unwrap();
    sent(&mut rx).await;
    assert_eq!(received(&mut rx).await.preview, "still");

    h.close(None, None).await.unwrap();
    let mut events = until(&mut rx, is_closed).await;
    events.extend(drain(&mut rx, Duration::from_millis(300)).await);
    let (code, _, by) = closed(&events);
    assert_eq!((code, by), (Some(1000), CloseBy::Client));
    assert!(
        messages(&events)
            .iter()
            .any(|m| (m.dir, m.kind) == (MessageDir::Info, MessageKind::Close)),
        "{events:?}"
    );
    eventually("server close 1000", || c.close_codes().contains(&1000)).await;
    assert!(!c.close_codes().iter().any(|c| *c != 1000));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_server_close_4000_bye() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text(r#"{"type":"close-4000"}"#)).await.unwrap();
    let mut events = until(&mut rx, is_closed).await;
    events.extend(drain(&mut rx, Duration::from_millis(300)).await);
    assert_eq!(
        closed(&events),
        (Some(4000), Some("bye".into()), CloseBy::Server)
    );
    assert!(
        messages(&events)
            .iter()
            .any(|m| (m.dir, m.kind) == (MessageDir::Info, MessageKind::Close)),
        "{events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_message_over_16_mib_closes_with_1009() {
    let c = chat_fx(|r, _| at_path(r, "/ws/big"), None).await;
    let (_h, mut rx, _cancel, _) = c.open("t").await;
    let events = until(&mut rx, is_closed).await;
    match closed(&events).2 {
        CloseBy::Error { error } => {
            assert_eq!(error.code, "ws.message_too_large");
            assert_eq!(
                error.detail.get("max").map(String::as_str),
                Some("16777216")
            );
            let bytes: u64 = error.detail["bytes"].parse().unwrap();
            assert!(bytes > 16_777_216, "{bytes}");
        }
        other => panic!("closed by {other:?}"),
    }
    eventually("server close 1009", || c.close_codes().contains(&1009)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_reconnect_after_drop_only_when_enabled() {
    // Enabled: drop → Reconnecting {1, 1000} + info reconnect → new Open.
    let c = chat_fx(
        |r, _| {
            at_path(r, "/ws/drop");
            r.realtime.as_mut().unwrap().reconnect = Some(true);
        },
        None,
    )
    .await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    let events = until(&mut rx, |e| matches!(e, SessionEvent::Reconnecting { .. })).await;
    assert!(!events.iter().any(is_closed), "{events:?}");
    assert_eq!(
        events.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 1000
        })
    );
    let events = until(&mut rx, |e| matches!(e, SessionEvent::Open { .. })).await;
    assert!(!events.iter().any(is_closed), "{events:?}");
    assert!(
        messages(&events)
            .iter()
            .any(|m| (m.dir, m.kind) == (MessageDir::Info, MessageKind::Reconnect)),
        "{events:?}"
    );
    assert_eq!(c.heads().len(), 2);

    // Disconnect while waiting to reconnect stops it.
    let events = until(&mut rx, |e| matches!(e, SessionEvent::Reconnecting { .. })).await;
    assert_eq!(
        events.last(),
        Some(&SessionEvent::Reconnecting {
            attempt: 1,
            delay_ms: 1000
        })
    );
    h.close(None, None).await.unwrap();
    let events = until(&mut rx, is_closed).await;
    assert_eq!(closed(&events).2, CloseBy::Client);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(c.heads().len(), 2, "reconnected after Disconnect");

    // Not set: Closed {code: None, by: server}, no reconnect.
    let c = chat_fx(|r, _| at_path(r, "/ws/drop"), None).await;
    let (_h, mut rx, _cancel, _) = c.open("t").await;
    let events = until(&mut rx, is_closed).await;
    let (code, _, by) = closed(&events);
    assert_eq!((code, by), (None, CloseBy::Server));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SessionEvent::Reconnecting { .. })),
        "{events:?}"
    );
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(c.heads().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_failed_reconnects_back_off_1_2_4_8_16_then_30_s() {
    let host = flaky_server().await;
    let c = chat_fx(
        |r, vars| {
            vars[0] = var("chatHost", &host);
            r.realtime.as_mut().unwrap().reconnect = Some(true);
        },
        None,
    )
    .await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    // Each attempt fails, so `attempt` keeps growing and the delay doubles up to 30 s.
    let want: [(u32, u64); 6] = [
        (1, 1_000),
        (2, 2_000),
        (3, 4_000),
        (4, 8_000),
        (5, 16_000),
        (6, 30_000),
    ];
    let mut got = Vec::new();
    let mut at = Vec::new();
    while got.len() < want.len() {
        let e = tokio::time::timeout(Duration::from_secs(40), rx.recv())
            .await
            .expect("no Reconnecting in time")
            .expect("events channel closed");
        assert!(!is_closed(&e), "{e:?}");
        if let SessionEvent::Reconnecting { attempt, delay_ms } = e {
            got.push((attempt, delay_ms));
            at.push(Instant::now());
        }
    }
    assert_eq!(got, want);
    // The engine waits the announced delay before the next attempt.
    for (k, pair) in at.windows(2).enumerate() {
        let gap = pair[1] - pair[0];
        let delay = Duration::from_millis(want[k].1);
        assert!(
            gap + Duration::from_millis(100) >= delay,
            "attempt {} after {gap:?}",
            k + 2
        );
    }
    h.close(None, None).await.unwrap();
    let events = until(&mut rx, is_closed).await;
    assert_eq!(closed(&events).2, CloseBy::Client);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_i_burst_arrives_in_order_with_consecutive_seq() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text(r#"{"type":"burst"}"#)).await.unwrap();
    let s = sent(&mut rx).await;
    let got = [
        received(&mut rx).await,
        received(&mut rx).await,
        received(&mut rx).await,
    ];
    let previews: Vec<_> = got.iter().map(|m| m.preview.as_str()).collect();
    assert_eq!(previews, ["m1", "m2", "m3"]);
    let seqs: Vec<_> = got.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [s.seq + 1, s.seq + 2, s.seq + 3]);
}

// ---------------------------------------------------------------- AC-13

/// Clears the log, asks the server for `count` texts of `bytes` bytes and reads them all.
/// Returns the seq of the command and of every text received.
async fn flood(
    c: &Chat,
    h: &SessionHandle,
    rx: &mut mpsc::Receiver<SessionEvent>,
    count: usize,
    bytes: usize,
) -> (u64, Vec<u64>) {
    c.fx.engine.clear_session_log("t").unwrap();
    let cmd = format!(r#"{{"type":"flood","count":{count},"bytes":{bytes}}}"#);
    h.send(text(&cmd)).await.unwrap();
    let s = sent(rx).await;
    let mut seqs = Vec::with_capacity(count);
    while seqs.len() < count {
        let m = received(rx).await;
        assert_eq!(m.size, bytes as u64);
        seqs.push(m.seq);
    }
    (s.seq, seqs)
}

fn not_found(c: &Chat, tab: &str, seq: u64) {
    let e = err_of(c.fx.engine.session_message(tab, seq));
    assert_eq!(e.code(), "session.message_not_found", "seq {seq}");
    assert_eq!(arg(&e, "seq"), Some(seq.to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_log_keeps_the_last_5000_messages() {
    let c = chat().await;
    let (r, mut rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 8).await;
    let h = r.unwrap();
    opened(&mut rx).await;
    // 1 sent command + 5 000 received = 5 001 messages; the oldest is dropped.
    let (cmd, seqs) = flood(&c, &h, &mut rx, 5_000, 8).await;
    not_found(&c, "t", cmd);
    for seq in [seqs[0], seqs[4_999]] {
        let body = c.fx.engine.session_message("t", seq).unwrap();
        assert_eq!(body.size, 8);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_log_drops_oldest_beyond_32_mib() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    let (_, seqs) = flood(&c, &h, &mut rx, 9, 4 * MIB).await;
    let kept = (seqs.iter())
        .filter(|s| c.fx.engine.session_message("t", **s).is_ok())
        .count();
    assert!(kept <= 8, "kept {kept}");
    not_found(&c, "t", seqs[0]);
    assert!(c.fx.engine.session_message("t", seqs[8]).is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_preview_64_kib_body_2_mib_truncated_binary_base64() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    let big = "a".repeat(3 * MIB);
    h.send(text(&big)).await.unwrap();
    let s = sent(&mut rx).await;
    assert_eq!(s.size, 3_145_728);
    assert_eq!(s.preview.len(), 65_536);
    let r = received(&mut rx).await;
    assert_eq!(r.preview.len(), 65_536);
    let body = c.fx.engine.session_message("t", s.seq).unwrap();
    assert_eq!(body.format, MessageFormat::Text);
    assert_eq!(body.data.len(), 2 * MIB);
    assert!(body.truncated);
    assert_eq!(body.size, 3_145_728);

    h.send(binary("AAEC")).await.unwrap();
    let s = sent(&mut rx).await;
    let body = c.fx.engine.session_message("t", s.seq).unwrap();
    assert_eq!(body.format, MessageFormat::Binary);
    assert_eq!(body.data, "AAEC");
    assert_eq!((body.size, body.truncated), (3, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_log_lasts_until_the_next_open_of_the_same_tab() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text("one")).await.unwrap();
    let a = sent(&mut rx).await.seq;
    received(&mut rx).await;
    h.close(None, None).await.unwrap();
    until(&mut rx, is_closed).await;
    assert_eq!(c.fx.engine.session_message("t", a).unwrap().data, "one");

    let _open = c.open("t").await;
    not_found(&c, "t", a);
}

#[tokio::test(flavor = "multi_thread")]
async fn events_wait_for_a_slow_listener_and_none_is_dropped() {
    let c = chat().await;
    let (r, mut rx, _cancel) = c.try_open("t", c.chat, SendContext::default(), 8).await;
    let h = r.unwrap();
    opened(&mut rx).await;
    h.send(text(r#"{"type":"flood","count":50,"bytes":8}"#))
        .await
        .unwrap();
    let s = sent(&mut rx).await;
    // Nobody reads for a while: the channel (8) fills up.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut seqs = Vec::new();
    while seqs.len() < 50 {
        seqs.push(received(&mut rx).await.seq);
    }
    let want: Vec<u64> = (s.seq + 1..=s.seq + 50).collect();
    assert_eq!(seqs, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_log_survives_close_and_clear_keeps_seq_growing() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text("one")).await.unwrap();
    let a = sent(&mut rx).await.seq;
    let b = received(&mut rx).await.seq;
    assert_eq!(c.fx.engine.session_message("t", a).unwrap().data, "one");
    c.fx.engine.clear_session_log("t").unwrap();
    not_found(&c, "t", a);
    not_found(&c, "t", b);

    h.send(text("two")).await.unwrap();
    let after = sent(&mut rx).await.seq;
    assert!(after > b, "{after} <= {b}");
    received(&mut rx).await;
    h.close(None, None).await.unwrap();
    until(&mut rx, is_closed).await;
    let body = c.fx.engine.session_message("t", after).unwrap();
    assert_eq!(body.data, "two");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_reopening_the_workspace_cancels_every_session() {
    let c = chat().await;
    let (_h1, mut rx1, _c1, _) = c.open("t1").await;
    let (_h2, mut rx2, _c2, _) = c.open("t2").await;
    c.fx.engine.open_workspace(c.fx.root()).await.unwrap();
    for rx in [&mut rx1, &mut rx2] {
        let events = until(rx, is_closed).await;
        assert_eq!(closed(&events).2, CloseBy::Cancelled);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_tab_without_session_is_not_open() {
    let c = chat().await;
    assert_eq!(
        err_of(c.fx.engine.session_message("nobody", 1)).code(),
        "session.not_open"
    );
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.close(None, None).await.unwrap();
    until(&mut rx, is_closed).await;
    assert_eq!(
        err_of(h.send(text("late")).await).code(),
        "session.not_open"
    );
    assert_eq!(err_of(h.close(None, None).await).code(), "session.not_open");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_g_forget_session_cancels_and_drops_the_log() {
    let c = chat().await;
    let (h, mut rx, _cancel, _) = c.open("t").await;
    h.send(text("hi")).await.unwrap();
    let seq = sent(&mut rx).await.seq;
    received(&mut rx).await;
    c.fx.engine.forget_session("t");
    let events = until(&mut rx, is_closed).await;
    assert_eq!(closed(&events).2, CloseBy::Cancelled);
    assert_eq!(
        err_of(c.fx.engine.session_message("t", seq)).code(),
        "session.not_open"
    );

    let (h, mut rx, _cancel, _) = c.open("u").await;
    h.send(text("hi")).await.unwrap();
    let seq = sent(&mut rx).await.seq;
    received(&mut rx).await;
    h.close(None, None).await.unwrap();
    until(&mut rx, is_closed).await;
    assert!(c.fx.engine.session_message("u", seq).is_ok());
    c.fx.engine.forget_session("u");
    assert_eq!(
        err_of(c.fx.engine.session_message("u", seq)).code(),
        "session.not_open"
    );
}
