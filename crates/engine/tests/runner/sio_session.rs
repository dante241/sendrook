//! Socket.IO sessions against the fixture server: connect, heartbeat, reconnect.
//!
//! The server is the engine's `fixture::sio` (Engine.IO 4): it sends
//! `0{sid,pingInterval: 300,pingTimeout: 200,maxPayload}` on open, answers `40[/ns,]{auth}`
//! with `40[/ns,]{"sid":"s-<n>"}` (`44 {"message": "invalid token"}` for auth token `bad`,
//! `"not authorized"` for `/private`), then pings `2` every `pingInterval`; it records
//! every text frame and close frame a client sends. The helpers here are shared with
//! `sio_events`.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_engine::{CancellationToken, EngineShared, SessionHandle};
use sendrook_model::{
    CloseBy, ErrorInfo, Id, Item, MessageDir, MessageKind, Request, RequestKind, SendContext,
    SessionEvent, SessionMessage, SocketioSpec, TrustDecision,
};
use sendrook_script::Limits;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::support::{
    Fx, both, collection, environment, request, store, team_options, var, workspace,
};

pub(crate) const TOKEN: &str = "k-7d1e";
pub(crate) const WAIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- model

/// `SIO Notifications`: Socket.IO at `url`, auth `{"token":"k-7d1e"}` (templated).
pub(crate) fn notifications(url: &str) -> Request {
    let mut r = request("SIO Notifications", "GET", url);
    r.kind = RequestKind::Socketio;
    r.socketio = Some(SocketioSpec {
        auth: r#"{"token":"{{token}}"}"#.into(),
        ..SocketioSpec::default()
    });
    r
}

/// `SIO root`: Socket.IO at `url` (main namespace), no auth.
pub(crate) fn root(url: &str) -> Request {
    let mut r = request("SIO root", "GET", url);
    r.kind = RequestKind::Socketio;
    r.socketio = Some(SocketioSpec::default());
    r
}

pub(crate) fn spec(r: &mut Request) -> &mut SocketioSpec {
    r.socketio.get_or_insert_with(SocketioSpec::default)
}

pub(crate) fn server(options: SioOptions) -> SioFixture {
    sio::spawn(options)
}

pub(crate) struct Lab {
    pub fx: Fx,
    _data: TempDir,
    ids: Vec<Id>,
}

/// One open session: its handle, its events and every event read so far.
pub(crate) struct Live {
    pub handle: SessionHandle,
    pub rx: mpsc::Receiver<SessionEvent>,
    pub cancel: CancellationToken,
    pub seen: Vec<SessionEvent>,
}

/// A workspace with `requests` and environment `Local` (`token` = `k-7d1e`), selected.
pub(crate) async fn lab(requests: Vec<Request>) -> Lab {
    let ids = requests.iter().map(|r| r.id).collect();
    let items = requests.into_iter().map(Item::Request).collect();
    let mut ws = workspace(vec![collection("Socket.IO", items)]);
    let env = environment("Local", vec![var("token", TOKEN)]);
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store, data.path(), Limits::default());
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    Lab {
        fx,
        _data: data,
        ids,
    }
}

impl Lab {
    /// Opens request `index` on tab `tab`, panicking on an error.
    pub(crate) async fn open(&self, tab: &str, index: usize) -> Live {
        let (tx, rx) = mpsc::channel(256);
        let cancel = CancellationToken::new();
        let r = (self.fx.engine)
            .open_session(
                tab,
                self.ids[index],
                SendContext::default(),
                tx,
                cancel.clone(),
            )
            .await;
        let handle = match r {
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
}

impl Live {
    /// The next event, recorded in `seen`.
    pub(crate) async fn next(&mut self) -> SessionEvent {
        let e = tokio::time::timeout(WAIT, self.rx.recv())
            .await
            .unwrap_or_else(|_| panic!("no session event in time; seen {:?}", self.seen))
            .expect("events channel closed");
        self.seen.push(e.clone());
        e
    }

    /// Reads events up to and including the first one `stop` accepts.
    pub(crate) async fn until(&mut self, stop: impl Fn(&SessionEvent) -> bool) -> SessionEvent {
        loop {
            let e = self.next().await;
            if stop(&e) {
                return e;
            }
        }
    }

    /// Reads up to the next message row `stop` accepts.
    pub(crate) async fn row(&mut self, stop: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
        let e = self
            .until(|e| matches!(e, SessionEvent::Message(m) if stop(m)))
            .await;
        match e {
            SessionEvent::Message(m) => m,
            _ => unreachable!(),
        }
    }

    /// Reads up to `SessionEvent::Open`.
    pub(crate) async fn opened(&mut self) {
        self.until(|e| matches!(e, SessionEvent::Open { .. })).await;
    }

    /// Reads up to `SessionEvent::Closed`; its `by`.
    pub(crate) async fn closed(&mut self) -> CloseBy {
        match self
            .until(|e| matches!(e, SessionEvent::Closed { .. }))
            .await
        {
            SessionEvent::Closed { by, .. } => by,
            _ => unreachable!(),
        }
    }

    /// Reads events for `wait`, or until the channel closes (the server's pings keep
    /// it from ever going quiet).
    pub(crate) async fn drain(&mut self, wait: Duration) {
        let until = tokio::time::Instant::now() + wait;
        while let Ok(Some(e)) = tokio::time::timeout_at(until, self.rx.recv()).await {
            self.seen.push(e);
        }
    }

    pub(crate) fn rows(&self) -> Vec<SessionMessage> {
        (self.seen.iter())
            .filter_map(|e| match e {
                SessionEvent::Message(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn opens(&self) -> usize {
        (self.seen.iter())
            .filter(|e| matches!(e, SessionEvent::Open { .. }))
            .count()
    }

    pub(crate) fn reconnects(&self) -> Vec<(u32, u64)> {
        (self.seen.iter())
            .filter_map(|e| match e {
                SessionEvent::Reconnecting { attempt, delay_ms } => Some((*attempt, *delay_ms)),
                _ => None,
            })
            .collect()
    }
}

/// The error a session closed with.
pub(crate) fn error_of(by: &CloseBy) -> &ErrorInfo {
    match by {
        CloseBy::Error { error } => error,
        other => panic!("expected a close by error, got {other:?}"),
    }
}

pub(crate) fn detail(e: &ErrorInfo, key: &str) -> Option<String> {
    e.detail.get(key).cloned()
}

pub(crate) fn is_info_open(m: &SessionMessage) -> bool {
    (m.dir, m.kind) == (MessageDir::Info, MessageKind::Open)
}

/// Polls `cond` for up to `WAIT`.
pub(crate) async fn eventually(what: &str, cond: impl Fn() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < WAIT, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros() as u64
}

/// An open packet as the fixture sends it.
pub(crate) const OPEN: &str =
    r#"0{"sid":"e-1","upgrades":[],"pingInterval":300,"pingTimeout":200,"maxPayload":1000000}"#;

/// A bare WebSocket server for packets the fixture never sends; its `http://` origin. It
/// sends `open` once a client connects (nothing when `None`) and answers each CONNECT
/// `40…` with `40[/ns,]{"sid":"s-1"}` followed by `after_connect`.
pub(crate) async fn scripted(open: Option<&'static str>, after_connect: Vec<WsMessage>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let after_connect = after_connect.clone();
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else {
                    return;
                };
                if let Some(open) = open
                    && ws.send(WsMessage::text(open)).await.is_err()
                {
                    return;
                }
                while let Some(Ok(msg)) = ws.next().await {
                    let WsMessage::Text(text) = msg else {
                        continue;
                    };
                    let Some(rest) = text.strip_prefix("40") else {
                        continue;
                    };
                    let ns = match rest.starts_with('/') {
                        true => &rest[..rest.find(',').map_or(rest.len(), |i| i + 1)],
                        false => "",
                    };
                    let answer = format!(r#"40{ns}{{"sid":"s-1"}}"#);
                    for m in std::iter::once(WsMessage::text(answer)).chain(after_connect.clone()) {
                        if ws.send(m).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    origin
}

/// Frames the server received that start with `prefix`.
pub(crate) fn frames_with(server: &SioFixture, prefix: &str) -> Vec<String> {
    (server.frames().into_iter())
        .filter(|f| f.starts_with(prefix))
        .collect()
}

// ---------------------------------------------------------------- connect

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_connect_sends_namespace_and_auth_after_the_open_packet() {
    let server = server(SioOptions::default());
    let mut with_auth = root(&server.url("/"));
    spec(&mut with_auth).auth = r#"{"a":1}"#.into();
    let lab = lab(vec![
        notifications(&server.url("/admin")),
        root(&server.url("/")),
        with_auth,
    ])
    .await;

    let mut admin = lab.open("a", 0).await;
    admin.opened().await;
    assert_eq!(server.frames()[0], r#"40/admin,{"token":"k-7d1e"}"#);
    admin.cancel.cancel();

    let mut main = lab.open("r", 1).await;
    main.opened().await;
    assert_eq!(
        frames_with(&server, "40"),
        [r#"40/admin,{"token":"k-7d1e"}"#, "40"]
    );
    main.cancel.cancel();

    let mut auth = lab.open("x", 2).await;
    auth.opened().await;
    assert_eq!(frames_with(&server, "40").last().unwrap(), r#"40{"a":1}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_one_open_after_connect_with_an_info_open_row() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    // `Open` comes once the server answered the CONNECT it received.
    assert_eq!(
        frames_with(&server, "40"),
        [r#"40/admin,{"token":"k-7d1e"}"#]
    );
    // AC-09.d: the info open row follows `Open`.
    let open = live.row(is_info_open).await;
    assert_eq!(open.event.as_deref(), Some("/admin"));
    assert_eq!(open.preview, "s-1");
    live.drain(Duration::from_millis(500)).await;
    assert_eq!(live.opens(), 1, "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_bad_open_packet_closes_by_error_open_invalid() {
    let server = server(SioOptions {
        bad_open: true,
        ..SioOptions::default()
    });
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    let by = live.closed().await;
    assert_eq!(error_of(&by).code, "sio.open_invalid");
    assert_eq!(live.opens(), 0, "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_g_refused_connect_closes_by_error_connect_error_without_reconnect() {
    let server = server(SioOptions::default());
    let mut bad = notifications(&server.url("/admin"));
    spec(&mut bad).auth = r#"{"token":"bad"}"#.into();
    let lab = lab(vec![notifications(&server.url("/private")), bad]).await;

    for (index, message) in [(0, "not authorized"), (1, "invalid token")] {
        let mut live = lab.open(&format!("t{index}"), index).await;
        let by = live.closed().await;
        let e = error_of(&by);
        assert_eq!(e.code, "sio.connect_error");
        assert_eq!(detail(e, "message").as_deref(), Some(message));
        live.drain(Duration::from_millis(300)).await;
        assert!(live.reconnects().is_empty(), "{:?}", live.seen);
        assert_eq!(live.opens(), 0, "{:?}", live.seen);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_post_response_script_is_skipped_with_a_warning_on_open() {
    let server = server(SioOptions::default());
    let mut r = notifications(&server.url("/admin"));
    r.scripts = both("", "pm.environment.set('post_ran', '1');");
    let lab = lab(vec![r]).await;
    (lab.fx.engine)
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    let mut live = lab.open("a", 0).await;
    let open = live.until(|e| matches!(e, SessionEvent::Open { .. })).await;
    let SessionEvent::Open { handshake } = open else {
        unreachable!()
    };
    assert!(
        (handshake.warnings.iter()).any(|d| d.code == "session.post_skipped"),
        "{:?}",
        handshake.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn connect_wait_expiry_is_connect_timeout_with_the_request_timeout() {
    // The server upgrades but never sends the open packet; `timeout_ms` 300 bounds the
    // wait for it (SIO_CONNECT_WAIT).
    let origin = scripted(None, vec![]).await;
    let mut once = notifications(&format!("{origin}/admin"));
    once.settings.timeout_ms = Some(300);
    spec(&mut once).reconnect = Some(false);
    let mut again = notifications(&format!("{origin}/admin"));
    again.settings.timeout_ms = Some(300);
    let lab = lab(vec![once, again]).await;

    let mut live = lab.open("a", 0).await;
    let by = live.closed().await;
    let e = error_of(&by);
    assert_eq!(e.code, "sio.connect_timeout");
    assert_eq!(detail(e, "ms").as_deref(), Some("300"));
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);

    // With reconnect on (the default) the expiry reconnects instead.
    let mut live = lab.open("b", 1).await;
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    assert_eq!(live.reconnects(), [(1, 1000)]);
    assert_eq!(live.opens(), 0, "{:?}", live.seen);
}

// ---------------------------------------------------------------- heartbeat

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_each_ping_gets_a_pong_within_a_second_with_rows() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    for _ in 0..3 {
        let ping = live
            .row(|m| (m.dir, m.kind) == (MessageDir::Received, MessageKind::Ping))
            .await;
        assert_eq!(ping.preview, "2");
        let pong = live
            .row(|m| (m.dir, m.kind) == (MessageDir::Sent, MessageKind::Pong))
            .await;
        assert_eq!(pong.preview, "3");
        assert!(
            pong.at_unix_us - ping.at_unix_us <= 1_000_000,
            "{ping:?} {pong:?}"
        );
    }
    eventually("3 pongs at the server", || {
        server.frames().iter().filter(|f| *f == "3").count() >= 3
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_silent_server_reconnects_after_ping_interval_plus_timeout() {
    let server = server(SioOptions {
        silent_ping: true,
        ..SioOptions::default()
    });
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    let open = live.row(is_info_open).await;
    let e = live
        .until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    let after_ms = (unix_us() - open.at_unix_us) / 1000;
    assert_eq!(live.reconnects(), [(1, 1000)], "{e:?}");
    assert!((400..=1500).contains(&after_ms), "{after_ms} ms");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_silent_server_without_reconnect_closes_by_error_ping_timeout() {
    let server = server(SioOptions {
        silent_ping: true,
        ..SioOptions::default()
    });
    let mut r = notifications(&server.url("/admin"));
    spec(&mut r).reconnect = Some(false);
    let lab = lab(vec![r]).await;
    let mut live = lab.open("a", 0).await;
    let by = live.closed().await;
    let e = error_of(&by);
    assert_eq!(e.code, "sio.ping_timeout");
    assert_eq!(detail(e, "ms").as_deref(), Some("500"));
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_no_pong_before_a_ping_and_no_ping_rows_before_open() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    live.row(|m| m.kind == MessageKind::Pong).await;
    // The server pings only after a successful CONNECT: the first frame is the CONNECT.
    assert_eq!(server.frames()[0], r#"40/admin,{"token":"k-7d1e"}"#);
    let open_at = (live.seen.iter())
        .position(|e| matches!(e, SessionEvent::Open { .. }))
        .unwrap();
    let early_heartbeat = (live.seen[..open_at].iter()).any(|e| {
        matches!(e, SessionEvent::Message(m) if matches!(m.kind, MessageKind::Ping | MessageKind::Pong))
    });
    assert!(!early_heartbeat, "{:?}", live.seen);
}

// ---------------------------------------------------------------- reconnect and close

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_lost_server_reconnects_and_connects_again_with_auth() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    server.kill();
    server.restart();
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    assert_eq!(live.reconnects(), [(1, 1000)]);
    live.opened().await;
    assert_eq!(server.handshakes().len(), 2);
    assert_eq!(
        frames_with(&server, "40"),
        [
            r#"40/admin,{"token":"k-7d1e"}"#,
            r#"40/admin,{"token":"k-7d1e"}"#
        ]
    );
    assert_eq!(live.opens(), 2);
    // AC-14.a: the info open row of the second connection follows its `Open`.
    live.row(|m| is_info_open(m) && m.preview == "s-2").await;
    let opens: Vec<String> = (live.rows().into_iter())
        .filter(is_info_open)
        .map(|m| m.preview)
        .collect();
    assert_eq!(opens, ["s-1", "s-2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_server_disconnect_closes_by_server_without_reconnect() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    (live.handle)
        .emit(sendrook_model::SioEmit {
            event: "bye".into(),
            args: "[]".into(),
            ack: false,
        })
        .await
        .unwrap();
    let by = live.closed().await;
    assert_eq!(by, CloseBy::Server);
    live.drain(Duration::from_secs(2)).await;
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_lost_server_without_reconnect_closes_by_error() {
    let server = server(SioOptions::default());
    let mut r = notifications(&server.url("/admin"));
    spec(&mut r).reconnect = Some(false);
    let lab = lab(vec![r]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    server.kill();
    let by = live.closed().await;
    assert!(matches!(by, CloseBy::Error { .. }), "{by:?}");
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_close_sends_disconnect_then_1000_and_closes_by_client() {
    let server = server(SioOptions::default());
    let lab = lab(vec![
        notifications(&server.url("/admin")),
        root(&server.url("/")),
    ])
    .await;

    let mut disconnects = Vec::new();
    for (index, disconnect) in [(0, "41/admin,"), (1, "41")] {
        let mut live = lab.open(&format!("t{index}"), index).await;
        live.opened().await;
        let start = Instant::now();
        live.handle.close(None, None).await.unwrap();
        let by = live.closed().await;
        assert!(
            start.elapsed() <= Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(by, CloseBy::Client);
        eventually("the close frame", || server.closes().len() > index).await;
        disconnects.push(disconnect);
        assert_eq!(frames_with(&server, "41"), disconnects);
        assert_eq!(server.closes()[index].0, 1000);
        // The disconnect packet is the last frame before the close frame.
        let frames = server.frames();
        assert_eq!(frames.last().map(String::as_str), Some(disconnect));
    }
}
