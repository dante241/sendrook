//! Fixture of the GraphQL subscription and Socket.IO app suite: workspace `dialects-api`
//! (environment `Local` selected, collection `Realtime` with `Prices`, `Prices legacy`,
//! `Prices once`, `SIO Notifications`, `SIO root`, plus the plain WebSocket request
//! `Socket` on the Socket.IO server) written in the on-disk layout of a temp folder over
//! the engine fixtures (`sendrook_engine::fixture::{sio, graphql_ws}`), opened and trusted
//! through IPC on the app's `MockRuntime` harness. The app has no secret store, so `apiKey`
//! is the plain value `k-plain`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_model::{
    Auth, Body, Collection, Environment, Extra, GraphqlWsSpec, Id, KeyValue, Request, RequestKind,
    RequestSettings, SavedEmit, SocketioSpec, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::{Listener, Manager};

pub use crate::support::{AppFx, Window, app, err, ok, permissions, read};

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Value of `apiKey` (a plain variable in the app suite).
pub const API_KEY: &str = "k-plain";

pub const PRICES_FILE: &str = "collections/realtime/prices.req.yaml";
pub const PRICES_LEGACY_FILE: &str = "collections/realtime/prices-legacy.req.yaml";
pub const PRICES_ONCE_FILE: &str = "collections/realtime/prices-once.req.yaml";
pub const SIO_NOTIFICATIONS_FILE: &str = "collections/realtime/sio-notifications.req.yaml";
pub const SIO_ROOT_FILE: &str = "collections/realtime/sio-root.req.yaml";
pub const SOCKET_FILE: &str = "collections/realtime/socket.req.yaml";

pub const ON_PRICE: &str = r#"subscription OnPrice { price(symbol: "BTC") { value at } }"#;
pub const ONCE: &str = "subscription Once { price { value } }";

// ---------------------------------------------------------------- requests

pub fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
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

/// A `kind: graphql` subscription request on `{{gqlUrl}}/graphql`.
pub fn subscription(name: &str, query: &str, operation: &str) -> Request {
    let mut r = request(name, RequestKind::Graphql, "POST", "{{gqlUrl}}/graphql");
    r.body = Body::Graphql {
        query: query.into(),
        variables: String::new(),
        operation_name: Some(operation.into()),
        extra: Extra::new(),
    };
    r.headers = vec![KeyValue::new("Authorization", "Bearer {{apiKey}}")];
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token": "{{apiKey}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

pub fn sio_notifications() -> Request {
    let mut r = request(
        "SIO Notifications",
        RequestKind::Socketio,
        "GET",
        "{{sioUrl}}/admin?token=1",
    );
    r.socketio = Some(SocketioSpec {
        auth: r#"{"token": "{{apiKey}}"}"#.into(),
        listeners: vec!["notify".into()],
        messages: vec![SavedEmit {
            name: "Join ops".into(),
            event: "join".into(),
            args: r#"["ops"]"#.into(),
            ack: true,
        }],
        ..SocketioSpec::default()
    });
    r
}

pub fn sio_root() -> Request {
    let mut r = request("SIO root", RequestKind::Socketio, "GET", "{{sioUrl}}");
    r.socketio = Some(SocketioSpec::default());
    r
}

// ---------------------------------------------------------------- dialects-api

fn write(root: &Path, rel: &str, text: &str) {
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

#[derive(Clone, Copy, Debug)]
pub struct DialectIds {
    pub ws: Id,
    pub local: Id,
    pub realtime: Id,
    pub prices: Id,
    pub prices_legacy: Id,
    pub prices_once: Id,
    pub sio_notifications: Id,
    pub sio_root: Id,
    /// Plain WebSocket request on the Socket.IO server.
    pub socket: Id,
}

/// Writes `dialects-api` under `dir`; `extra` requests go to `Realtime` after the others.
fn write_dialects(
    dir: &Path,
    gql_url: &str,
    sio_url: &str,
    socket_url: &str,
    extra: &[Request],
) -> (PathBuf, DialectIds) {
    let root = dir.join("dialects-api");
    let ws = Id::new();
    write(
        &root,
        "sendrook.yaml",
        &format!("id: {ws}\nname: dialects-api\nformat_version: 9\n"),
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
    write(
        &root,
        "collections/realtime/_collection.yaml",
        &to_yaml(&realtime).unwrap(),
    );

    let prices = subscription("Prices", ON_PRICE, "OnPrice");
    let mut prices_legacy = subscription("Prices legacy", ON_PRICE, "OnPrice");
    prices_legacy.graphql_ws.as_mut().unwrap().protocol = sendrook_model::GraphqlWsProtocol::Legacy;
    let prices_once = subscription("Prices once", ONCE, "Once");
    let notifications = sio_notifications();
    let root_sio = sio_root();
    let socket = request("Socket", RequestKind::Websocket, "GET", socket_url);
    for (file, r) in [
        (PRICES_FILE, &prices),
        (PRICES_LEGACY_FILE, &prices_legacy),
        (PRICES_ONCE_FILE, &prices_once),
        (SIO_NOTIFICATIONS_FILE, &notifications),
        (SIO_ROOT_FILE, &root_sio),
        (SOCKET_FILE, &socket),
    ] {
        write(&root, file, &to_yaml(r).unwrap());
    }
    for (i, r) in extra.iter().enumerate() {
        write(
            &root,
            &format!("collections/realtime/extra-{i}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }

    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("gqlUrl", gql_url),
            var("sioUrl", sio_url),
            var("apiKey", API_KEY),
        ],
        extra: Extra::new(),
    };
    write(
        &root,
        "environments/local.env.yaml",
        &to_yaml(&local).unwrap(),
    );
    write(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", local.id),
    );
    let ids = DialectIds {
        ws,
        local: local.id,
        realtime: realtime.id,
        prices: prices.id,
        prices_legacy: prices_legacy.id,
        prices_once: prices_once.id,
        sio_notifications: notifications.id,
        sio_root: root_sio.id,
        socket: socket.id,
    };
    (root, ids)
}

// ---------------------------------------------------------------- app fixture

/// The app with `dialects-api` open and trusted in `main`, over its own servers.
pub struct DialectFx {
    pub h: AppFx,
    pub ids: DialectIds,
    /// Ids of the `extra` requests, in order.
    pub extra: Vec<Id>,
    pub root: PathBuf,
    pub sio: SioFixture,
    pub gql: GqlFixture,
    _dir: tempfile::TempDir,
}

/// `dialects-api` over default Socket.IO and graphql-ws fixtures, no extra request.
pub fn dialect_fx() -> DialectFx {
    dialect_fx_with(Vec::new())
}

/// `dialects-api` with the requests `extra` appended to `Realtime`.
pub fn dialect_fx_with(extra: Vec<Request>) -> DialectFx {
    let sio = sio::spawn(SioOptions::default());
    let gql = graphql_ws::spawn(GqlOptions::default());
    let dir = tempfile::tempdir().unwrap();
    let gql_url = format!("http://{}", gql.addr);
    let socket_url = format!("ws://{}/socket.io/?EIO=4&transport=websocket", sio.addr);
    let (root, ids) = write_dialects(dir.path(), &gql_url, &sio.url(""), &socket_url, &extra);
    let h = app();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    DialectFx {
        h,
        ids,
        extra: extra.iter().map(|r| r.id).collect(),
        root,
        sio,
        gql,
        _dir: dir,
    }
}

impl DialectFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// Makes `tab` (showing `request`) the one tab of `main`'s saved state.
    pub fn own_tab(&self, tab: &str, request: Id) {
        ok(
            self.main(),
            "workspace_local_set",
            json!({ "state": {
                "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
                "active_tab": tab, "secondary_tab": null, "focused_pane": "primary"
            } }),
        );
    }

    /// `main` listens on `session://<tab>` then opens `request` there.
    pub fn open(&self, tab: &str, request: Id) -> Sink {
        self.own_tab(tab, request);
        let events = on_window(self.main(), &format!("session://{tab}"));
        let r = ok(self.main(), "session_open", send_args(tab, request));
        assert_eq!(r, Value::Null);
        events
    }

    /// A second window, opened from `main` onto `request`.
    pub fn other_window(&self, request: Id) -> Window {
        let receipt = ok(
            self.main(),
            "window_open",
            json!({ "target": { "type": "request", "request_id": request } }),
        );
        let label = receipt["label"].as_str().unwrap().to_owned();
        let until = Instant::now() + WAIT;
        loop {
            if let Some(w) = self.h.app.get_webview_window(&label) {
                return w;
            }
            assert!(Instant::now() < until, "window {label} was not created");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits (≤ 5 s) until the Socket.IO server has seen a client frame `frame`.
    pub fn sio_frame(&self, frame: &str) {
        let until = Instant::now() + WAIT;
        while !self.sio.frames().iter().any(|f| f == frame) {
            assert!(
                Instant::now() < until,
                "no frame {frame} in {:?}",
                self.sio.frames()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(v) = self.all().into_iter().find(|v| pred(v)) {
                return v;
            }
            assert!(
                Instant::now() < until,
                "no {what} event in {:?}",
                self.all()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits for the event of `type`.
    pub fn wait_type(&self, ty: &str) -> Value {
        self.wait(ty, |v| v["type"] == ty)
    }

    /// Waits (≤ 5 s) until `n` events match `pred`; returns them in order.
    pub fn wait_n(&self, what: &str, n: usize, pred: impl Fn(&Value) -> bool) -> Vec<Value> {
        let until = Instant::now() + WAIT;
        loop {
            let got: Vec<Value> = self.all().into_iter().filter(|v| pred(v)).collect();
            if got.len() >= n {
                return got;
            }
            assert!(
                Instant::now() < until,
                "{} of {n} {what} events in {:?}",
                got.len(),
                self.all()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    Sink(sink)
}

/// A fresh opaque tab id, as the UI makes one.
pub fn tab_id() -> String {
    format!("tab-{}", Id::new())
}

pub fn send_args(tab: &str, id: Id) -> Value {
    json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false })
}

/// `code` of an IPC error value.
pub fn code(e: &Value) -> String {
    e["code"].as_str().unwrap_or_default().to_owned()
}
