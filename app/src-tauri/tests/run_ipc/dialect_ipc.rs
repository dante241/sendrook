//! IPC of Socket.IO and GraphQL subscription sessions: `session_open`, `session_emit`
//! and `session_close` against the engine fixture servers
//! (`sendrook_engine::fixture::{graphql_ws, sio}`), their `session://<tab_id>` events
//! (`SessionEvent` JSON) in the window that owns the tab, and the `{code, message,
//! detail}` errors of `session_emit`.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_model::{
    Auth, Body, Collection, Environment, Extra, GraphqlWsSpec, Id, Request, RequestKind,
    RequestSettings, SocketioSpec, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

// ---------------------------------------------------------------- fixture

fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// Workspace `dialects-api` (env `Local` selected) open and trusted in `main`, with
/// `Prices` (a graphql-ws subscription), `SIO Notifications` (Socket.IO namespace
/// `/admin`) and `Socket` (a plain WebSocket request) over the fixture servers.
struct Dialects {
    h: Harness,
    prices: Id,
    notifications: Id,
    socket: Id,
    sio: SioFixture,
    _gql: GqlFixture,
    _dir: tempfile::TempDir,
}

fn dialects() -> Dialects {
    let sio = sio::spawn(SioOptions::default());
    let gql = graphql_ws::spawn(GqlOptions::default());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("dialects-api");
    put(
        &root,
        "sendrook.yaml",
        &format!("id: {}\nname: dialects-api\nformat_version: 9\n", Id::new()),
    );
    let realtime = Collection {
        id: Id::new(),
        name: "Realtime".into(),
        auth: Auth::None,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![],
        scripts: Default::default(),
        extra: Extra::new(),
    };
    put(
        &root,
        "collections/realtime/_collection.yaml",
        &to_yaml(&realtime).unwrap(),
    );

    let mut prices = request("Prices", RequestKind::Graphql, "POST", "{{gqlUrl}}/graphql");
    prices.body = Body::Graphql {
        query: r#"subscription OnPrice { price(symbol: "BTC") { value at } }"#.into(),
        variables: String::new(),
        operation_name: Some("OnPrice".into()),
        extra: Extra::new(),
    };
    prices.graphql_ws = Some(GraphqlWsSpec::default());
    let mut notifications = request(
        "SIO Notifications",
        RequestKind::Socketio,
        "GET",
        "{{sioUrl}}/admin",
    );
    notifications.socketio = Some(SocketioSpec::default());
    let socket_url = format!("ws://{}/socket.io/?EIO=4&transport=websocket", sio.addr);
    let socket = request("Socket", RequestKind::Websocket, "GET", &socket_url);
    for (file, r) in [
        ("prices", &prices),
        ("sio-notifications", &notifications),
        ("socket", &socket),
    ] {
        let rel = format!("collections/realtime/{file}.req.yaml");
        put(&root, &rel, &to_yaml(r).unwrap());
    }

    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("gqlUrl", &format!("http://{}", gql.addr)),
            var("sioUrl", &sio.url("")),
        ],
        extra: Extra::new(),
    };
    put(
        &root,
        "environments/local.env.yaml",
        &to_yaml(&local).unwrap(),
    );
    put(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", local.id),
    );

    let h = harness();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    Dialects {
        h,
        prices: prices.id,
        notifications: notifications.id,
        socket: socket.id,
        sio,
        _gql: gql,
        _dir: dir,
    }
}

impl Dialects {
    /// Makes `tab` (showing `request`) the one tab of `main`.
    fn own_tab(&self, tab: &str, request: Id) {
        let state = json!({
            "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
            "active_tab": tab,
            "secondary_tab": null,
            "focused_pane": "primary"
        });
        ok(
            &self.h.main,
            "workspace_local_set",
            json!({ "state": state }),
        );
    }

    /// `main` owns `tab`, listens on `session://<tab>` and opens `request` there.
    fn open(&self, tab: &str, request: Id) -> Events {
        self.own_tab(tab, request);
        let events = Events(record(&self.h.main, &format!("session://{tab}")));
        let args = json!({ "tabId": tab, "id": request, "promptAnswers": {}, "remember": false });
        assert_eq!(ok(&self.h.main, "session_open", args), Value::Null);
        events
    }

    /// Opens `SIO Notifications` in a fresh tab and waits for its `open` event.
    fn open_notifications(&self) -> (String, Events) {
        let tab = new_tab();
        let events = self.open(&tab, self.notifications);
        events.wait("open", |v| v["type"] == "open");
        (tab, events)
    }

    fn emit(&self, tab: &str, args: &str, ack: bool) -> Result<Value, Value> {
        let emit = json!({ "event": "join", "args": args, "ack": ack });
        invoke(
            &self.h.main,
            "session_emit",
            json!({ "tabId": tab, "emit": emit }),
        )
    }
}

fn new_tab() -> String {
    format!("tab-{}", Id::new())
}

/// `session://<tab>` payloads delivered to one window.
struct Events(std::sync::Arc<std::sync::Mutex<Vec<Value>>>);

impl Events {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) until `n` events match `pred`; returns them in order.
    fn wait_n(&self, what: &str, n: usize, pred: impl Fn(&Value) -> bool) -> Vec<Value> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let got: Vec<Value> = self.all().into_iter().filter(|v| pred(v)).collect();
            if got.len() >= n {
                return got;
            }
            assert!(Instant::now() < until, "no {what} in {:?}", self.all());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        self.wait_n(what, 1, pred).remove(0)
    }
}

fn is_next(v: &Value) -> bool {
    v["type"] == "message" && v["kind"] == "data" && v["event"] == "next"
}

/// An IPC error of the `{ code, message, detail? }` shape (AR-62).
fn error_shape(e: &Value) {
    assert!(e["code"].is_string(), "{e}");
    assert!(e["message"].is_string(), "{e}");
}

// ---------------------------------------------------------------- tests

#[test]
fn ac19_a_subscription_open_emits_open_then_three_next_and_close_is_by_client() {
    let fx = dialects();
    let tab = new_tab();
    let events = fx.open(&tab, fx.prices);
    events.wait_n("3 next messages", 3, is_next);
    let all = events.all();
    let open = all.iter().position(|v| v["type"] == "open");
    let first = all.iter().position(is_next);
    assert!(open.is_some() && open < first, "{all:?}");

    let close = json!({ "tabId": tab });
    assert_eq!(ok(&fx.h.main, "session_close", close), Value::Null);
    let closed = events.wait("closed", |v| v["type"] == "closed");
    assert_eq!(closed["by"]["kind"], "client", "{closed}");
}

#[test]
fn ac19_b_emit_with_ack_reaches_the_server_and_the_ack_row_the_window() {
    let fx = dialects();
    let (tab, events) = fx.open_notifications();
    assert_eq!(fx.emit(&tab, r#"["ops"]"#, true), Ok(Value::Null));
    let frame = r#"42/admin,1["join","ops"]"#;
    let until = Instant::now() + Duration::from_secs(5);
    while !fx.sio.frames().iter().any(|f| f == frame) {
        assert!(Instant::now() < until, "{:?}", fx.sio.frames());
        thread::sleep(Duration::from_millis(10));
    }
    let ack = events.wait("ack message", |v| {
        v["type"] == "message" && v["kind"] == "ack"
    });
    assert_eq!(ack["ack_id"], 1, "{ack}");
}

#[test]
fn ac19_c_emit_on_a_websocket_session_is_cmd_unsupported() {
    let fx = dialects();
    let tab = new_tab();
    let events = fx.open(&tab, fx.socket);
    events.wait("open", |v| v["type"] == "open");
    let e = fx.emit(&tab, r#"["ops"]"#, false).unwrap_err();
    error_shape(&e);
    assert_eq!(e["code"], "session.cmd_unsupported", "{e}");
    assert_eq!(e["detail"]["cmd"], "emit", "{e}");
}

#[test]
fn ac19_c_emit_on_a_tab_without_session_is_not_open() {
    let fx = dialects();
    let tab = new_tab();
    fx.own_tab(&tab, fx.notifications);
    let e = fx.emit(&tab, r#"["ops"]"#, false).unwrap_err();
    error_shape(&e);
    assert_eq!(e["code"], "session.not_open", "{e}");
}

#[test]
fn ac19_c_emit_with_object_args_is_emit_invalid_not_array() {
    let fx = dialects();
    let (tab, _events) = fx.open_notifications();
    let e = fx.emit(&tab, r#"{"a":1}"#, false).unwrap_err();
    error_shape(&e);
    assert_eq!(e["code"], "sio.emit_invalid", "{e}");
    assert_eq!(e["detail"]["reason"], "not_array", "{e}");
}

#[test]
fn ac19_e_a_second_window_gets_no_session_event_of_main_s_tab() {
    let fx = dialects();
    let target = json!({ "type": "request", "request_id": fx.notifications });
    let receipt = ok(&fx.h.main, "window_open", json!({ "target": target }));
    let label = receipt["label"].as_str().unwrap();
    let other = fx.h.main.app_handle().get_webview_window(label).unwrap();
    let tab = new_tab();
    let elsewhere = Events(record(&other, &format!("session://{tab}")));

    let events = fx.open(&tab, fx.prices);
    events.wait_n("3 next messages", 3, is_next);
    let (sio_tab, sio_events) = fx.open_notifications();
    let sio_elsewhere = Events(record(&other, &format!("session://{sio_tab}")));
    assert_eq!(fx.emit(&sio_tab, r#"["ops"]"#, true), Ok(Value::Null));
    sio_events.wait("ack message", |v| v["kind"] == "ack");
    ok(&fx.h.main, "session_close", json!({ "tabId": tab }));
    events.wait("closed", |v| v["type"] == "closed");
    thread::sleep(Duration::from_millis(200));
    assert!(elsewhere.all().is_empty(), "{:?}", elsewhere.all());
    assert!(sio_elsewhere.all().is_empty(), "{:?}", sio_elsewhere.all());
}
