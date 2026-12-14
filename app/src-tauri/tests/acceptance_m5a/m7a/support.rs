//! Fixture of the GraphQL / realtime app suite. The servers are self-contained: a GraphQL
//! server (hyper: `POST /graphql` answers introspection with the 18-type schema fixture
//! and anything else with the continent reply, `/graphql-500` → 500 `oops`) and a
//! WebSocket server (`accept_hdr_async`: `/ws/chat` picks `chat.v2` when offered, echoes,
//! `{"type":"close-4000"}` → close 4000 `bye`), both on 127.0.0.1 and recording what they
//! see. `proto-api` (env `Local` selected, collection `Protocols` with Bearer `t-plain`)
//! is written in the on-disk layout of a temp folder, then opened and trusted through IPC
//! on the app's `MockRuntime` harness of this binary.

#![allow(dead_code)]

use std::convert::Infallible;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use sendrook_model::{
    Auth, BearerAuth, Body, Collection, Environment, Extra, Id, KeyValue, MessageFormat,
    RealtimeSpec, Request, RequestKind, RequestSettings, SavedMessage, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::Listener;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as WsRequest, Response as WsResponse,
};
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

pub use crate::support::{AppFx, Window, app, err, invoke, ok, read};

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Bearer token of `Protocols` (the app suite has no secret store).
pub const TOKEN: &str = "t-plain";

/// The artboard document of `Countries` (12 lines).
pub const COUNTRIES_QUERY: &str = "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n    countries {\n      code\n      name\n      cap\n    }\n  }\n}\n\nsubscription OnPrice { price(symbol: \"BTC\") { value at } }";
pub const COUNTRIES_VARIABLES: &str = "{\"continent\": \"{{continent}}\"}";
const CONTINENT_REPLY: &str = r#"{"data":{"continent":{"name":"Asia","countries":[{"code":"VN","name":"Vietnam"},{"code":"JP","name":"Japan"}]}}}"#;

// ---------------------------------------------------------------- recording

/// One request a fixture server received (header names lower-cased).
#[derive(Debug, Clone)]
pub struct Hit {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Hit {
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }

    pub fn header_all(&self, name: &str) -> Vec<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

type Hits = Arc<Mutex<Vec<Hit>>>;

fn hits_on(hits: &Hits, path: &str) -> Vec<Hit> {
    hits.lock()
        .unwrap()
        .iter()
        .filter(|h| h.path == path)
        .cloned()
        .collect()
}

// ---------------------------------------------------------------- schema fixture

fn named(name: &str) -> Value {
    let kind = match name {
        "ID" | "String" | "Boolean" | "Int" | "Float" => "SCALAR",
        _ => "OBJECT",
    };
    json!({ "kind": kind, "name": name, "ofType": null })
}

fn non_null(t: Value) -> Value {
    json!({ "kind": "NON_NULL", "name": null, "ofType": t })
}

fn list_of(t: Value) -> Value {
    json!({ "kind": "LIST", "name": null, "ofType": t })
}

fn arg(name: &str, ty: Value) -> Value {
    json!({ "name": name, "description": null, "type": ty, "defaultValue": null })
}

fn field(name: &str, ty: Value, args: Vec<Value>, description: Option<&str>) -> Value {
    json!({
        "name": name, "description": description, "args": args, "type": ty,
        "isDeprecated": false, "deprecationReason": null
    })
}

fn object(name: &str, fields: Vec<Value>) -> Value {
    json!({
        "kind": "OBJECT", "name": name, "description": null, "fields": fields,
        "inputFields": null, "interfaces": [], "enumValues": null, "possibleTypes": null
    })
}

fn scalar(name: &str) -> Value {
    json!({
        "kind": "SCALAR", "name": name, "description": null, "fields": null,
        "inputFields": null, "interfaces": null, "enumValues": null, "possibleTypes": null
    })
}

fn enumeration(name: &str, values: &[&str]) -> Value {
    let values: Vec<Value> = values
        .iter()
        .map(|v| json!({ "name": v, "description": null, "isDeprecated": false, "deprecationReason": null }))
        .collect();
    json!({
        "kind": "ENUM", "name": name, "description": null, "fields": null,
        "inputFields": null, "interfaces": null, "enumValues": values, "possibleTypes": null
    })
}

/// `__schema` of the schema fixture: exactly 18 types.
pub fn schema_fixture() -> Value {
    let id = || non_null(named("ID"));
    let string = || non_null(named("String"));
    let country_list = || non_null(list_of(non_null(named("Country"))));
    let name_only = |n: &str| object(n, vec![field("name", named("String"), vec![], None)]);
    let types = vec![
        object(
            "Query",
            vec![
                field(
                    "continent",
                    named("Continent"),
                    vec![arg("code", id())],
                    None,
                ),
                field("countries", country_list(), vec![], None),
                field("country", named("Country"), vec![arg("code", id())], None),
            ],
        ),
        object(
            "Mutation",
            vec![field(
                "addCountry",
                named("Country"),
                vec![arg("code", id()), arg("name", string())],
                None,
            )],
        ),
        object(
            "Continent",
            vec![
                field("code", id(), vec![], None),
                field("name", string(), vec![], None),
                field("countries", country_list(), vec![], None),
            ],
        ),
        object(
            "Country",
            vec![
                field("code", id(), vec![], None),
                field("name", string(), vec![], None),
                field(
                    "capital",
                    named("String"),
                    vec![],
                    Some("Capital city, **if any**"),
                ),
                field("currency", named("String"), vec![], None),
                field(
                    "languages",
                    non_null(list_of(non_null(named("Language")))),
                    vec![],
                    None,
                ),
            ],
        ),
        object(
            "Language",
            vec![
                field("code", id(), vec![], None),
                field("name", named("String"), vec![], None),
            ],
        ),
        scalar("ID"),
        scalar("String"),
        scalar("Boolean"),
        scalar("Int"),
        scalar("Float"),
        name_only("__Schema"),
        name_only("__Type"),
        enumeration(
            "__TypeKind",
            &[
                "SCALAR",
                "OBJECT",
                "INTERFACE",
                "UNION",
                "ENUM",
                "INPUT_OBJECT",
                "LIST",
                "NON_NULL",
            ],
        ),
        name_only("__Field"),
        name_only("__InputValue"),
        name_only("__EnumValue"),
        name_only("__Directive"),
        enumeration("__DirectiveLocation", &["QUERY", "MUTATION", "FIELD"]),
    ];
    json!({
        "queryType": { "name": "Query" },
        "mutationType": { "name": "Mutation" },
        "subscriptionType": null,
        "types": types,
        "directives": []
    })
}

// ---------------------------------------------------------------- GraphQL server

pub struct GqlServer {
    pub base: String,
    hits: Hits,
}

impl GqlServer {
    pub fn on(&self, path: &str) -> Vec<Hit> {
        hits_on(&self.hits, path)
    }

    pub fn count(&self, path: &str) -> usize {
        self.on(path).len()
    }
}

async fn read_body(mut body: hyper::body::Incoming) -> Vec<u8> {
    use hyper::body::Body as _;
    let mut out = Vec::new();
    while let Some(frame) = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
        let Ok(frame) = frame else { break };
        if let Ok(data) = frame.into_data() {
            out.extend_from_slice(&data);
        }
    }
    out
}

fn reply(status: u16, content_type: &str, body: String) -> hyper::Response<String> {
    hyper::Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(body)
        .unwrap()
}

async fn answer(
    req: hyper::Request<hyper::body::Incoming>,
    hits: Hits,
    schema: Arc<String>,
) -> hyper::Response<String> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let headers = req
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let body = read_body(req.into_body()).await;
    let hit = Hit {
        method,
        path: path.clone(),
        headers,
        body,
    };
    let introspection = hit.body_text().contains("__schema");
    hits.lock().unwrap().push(hit);
    match path.as_str() {
        "/graphql" if introspection => reply(200, "application/json", (*schema).clone()),
        "/graphql" => reply(200, "application/json", CONTINENT_REPLY.into()),
        "/graphql-500" => reply(500, "text/plain", "oops".into()),
        "/graphql-html" => reply(200, "text/html", "<p>no</p>".into()),
        _ => reply(404, "text/plain", String::new()),
    }
}

async fn graphql_server() -> GqlServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits: Hits = Arc::default();
    let rec = hits.clone();
    let schema = Arc::new(json!({ "data": { "__schema": schema_fixture() } }).to_string());
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (rec, schema) = (rec.clone(), schema.clone());
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| {
                    let (rec, schema) = (rec.clone(), schema.clone());
                    async move { Ok::<_, Infallible>(answer(req, rec, schema).await) }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                    .await;
            });
        }
    });
    GqlServer {
        base: format!("http://{addr}"),
        hits,
    }
}

// ---------------------------------------------------------------- WebSocket server

#[derive(Default)]
struct WsState {
    hits: Mutex<Vec<Hit>>,
    /// Close codes received, in order (`None` = close frame without a code).
    closes: Mutex<Vec<Option<u16>>>,
    /// Connections whose socket ended (close frame or TCP close).
    ended: AtomicUsize,
}

pub struct WsServer {
    /// `127.0.0.1:<port>`.
    pub host: String,
    state: Arc<WsState>,
}

impl WsServer {
    /// Handshakes received, in order.
    pub fn hits(&self) -> Vec<Hit> {
        self.state.hits.lock().unwrap().clone()
    }

    pub fn closes(&self) -> Vec<Option<u16>> {
        self.state.closes.lock().unwrap().clone()
    }

    pub fn ended(&self) -> usize {
        self.state.ended.load(Ordering::SeqCst)
    }

    /// Waits (≤ 5 s) until `n` connections ended.
    pub fn wait_ended(&self, n: usize) {
        let until = Instant::now() + WAIT;
        while self.ended() < n {
            assert!(Instant::now() < until, "the server saw no close");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

async fn ws_conn(tcp: tokio::net::TcpStream, state: Arc<WsState>) {
    let rec = state.clone();
    // The callback type is tungstenite's.
    #[allow(clippy::result_large_err)]
    let callback =
        move |req: &WsRequest, mut resp: WsResponse| -> Result<WsResponse, ErrorResponse> {
            let hit = Hit {
                method: req.method().to_string(),
                path: req.uri().path().to_string(),
                headers: req
                    .headers()
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
                    .collect(),
                body: vec![],
            };
            let offered = hit
                .header_all("sec-websocket-protocol")
                .iter()
                .flat_map(|v| v.split(',').map(|p| p.trim().to_owned()))
                .any(|p| p == "chat.v2");
            rec.hits.lock().unwrap().push(hit);
            if offered {
                resp.headers_mut().insert(
                    "sec-websocket-protocol",
                    HeaderValue::from_static("chat.v2"),
                );
            }
            Ok(resp)
        };
    let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(tcp, callback).await else {
        return;
    };
    while let Some(Ok(msg)) = ws.next().await {
        match msg {
            Message::Text(t) => {
                let t = t.as_str().to_owned();
                if t == r#"{"type":"close-4000"}"# {
                    let _ = ws
                        .close(Some(CloseFrame {
                            code: CloseCode::from(4000),
                            reason: "bye".into(),
                        }))
                        .await;
                } else if ws.send(Message::text(t)).await.is_err() {
                    break;
                }
            }
            Message::Binary(b) => {
                if ws.send(Message::binary(b)).await.is_err() {
                    break;
                }
            }
            Message::Close(frame) => {
                state
                    .closes
                    .lock()
                    .unwrap()
                    .push(frame.map(|f| u16::from(f.code)));
            }
            _ => {}
        }
    }
    state.ended.fetch_add(1, Ordering::SeqCst);
}

async fn ws_server() -> WsServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(WsState::default());
    let st = state.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(ws_conn(tcp, st.clone()));
        }
    });
    WsServer {
        host: addr.to_string(),
        state,
    }
}

// ---------------------------------------------------------------- proto-api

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

pub fn graphql_body(query: &str, variables: &str, operation_name: Option<&str>) -> Body {
    Body::Graphql {
        query: query.into(),
        variables: variables.into(),
        operation_name: operation_name.map(str::to_owned),
        extra: Extra::new(),
    }
}

fn countries() -> Request {
    let mut r = request(
        "Countries",
        RequestKind::Graphql,
        "POST",
        "{{countriesApi}}/graphql",
    );
    r.body = graphql_body(COUNTRIES_QUERY, COUNTRIES_VARIABLES, Some("Countries"));
    r
}

fn chat_stream() -> Request {
    let mut r = request(
        "Chat stream",
        RequestKind::Websocket,
        "GET",
        "ws://{{chatHost}}/ws/chat?room=ops",
    );
    r.headers = vec![
        KeyValue::new("Sec-WebSocket-Protocol", "chat.v2"),
        KeyValue::new("X-Trace", "t1"),
    ];
    r.realtime = Some(RealtimeSpec {
        messages: vec![SavedMessage {
            name: "ping".into(),
            format: MessageFormat::Json,
            text: r#"{"type":"ping"}"#.into(),
        }],
        ping_interval_s: None,
        reconnect: None,
        extra: Extra::new(),
    });
    r
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[derive(Clone, Copy, Debug)]
pub struct ProtoIds {
    pub ws: Id,
    pub local: Id,
    pub protocols: Id,
    pub countries: Id,
    pub chat: Id,
    pub prices: Id,
    pub get_json: Id,
}

/// Writes `proto-api` under `dir` for the given servers, with `extra` requests appended to
/// `Protocols`.
fn write_proto(dir: &Path, gql: &str, chat_host: &str, extra: &[Request]) -> (PathBuf, ProtoIds) {
    let root = dir.join("proto-api");
    let ws = Id::new();
    write(
        &root,
        "sendrook.yaml",
        &format!("id: {ws}\nname: proto-api\nformat_version: 7\n"),
    );
    let protocols = Collection {
        id: Id::new(),
        name: "Protocols".into(),
        auth: Auth::Bearer(BearerAuth {
            token: TOKEN.into(),
            prefix: None,
            extra: Extra::new(),
        }),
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
        "collections/protocols/_collection.yaml",
        &to_yaml(&protocols).unwrap(),
    );
    let (c, w) = (countries(), chat_stream());
    let s = request(
        "Live prices",
        RequestKind::Sse,
        "GET",
        "http://{{sseHost}}/sse/prices",
    );
    let g = request(
        "Get JSON",
        RequestKind::Http,
        "GET",
        "{{countriesApi}}/graphql-html",
    );
    let mut all = vec![c.clone(), w.clone(), s.clone(), g.clone()];
    all.extend(extra.iter().cloned());
    for (i, r) in all.iter().enumerate() {
        write(
            &root,
            &format!("collections/protocols/r{i}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("countriesApi", gql),
            var("chatHost", chat_host),
            // No SSE server in the app suite: nothing listens on port 9.
            var("sseHost", "127.0.0.1:9"),
            var("continent", "AS"),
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
    let ids = ProtoIds {
        ws,
        local: local.id,
        protocols: protocols.id,
        countries: c.id,
        chat: w.id,
        prices: s.id,
        get_json: g.id,
    };
    (root, ids)
}

// ---------------------------------------------------------------- app fixture

/// The app with `proto-api` open and trusted in `main`, over its own servers.
pub struct ProtoFx {
    pub h: AppFx,
    pub gql: GqlServer,
    pub wss: WsServer,
    pub ids: ProtoIds,
    pub root: PathBuf,
    _dir: tempfile::TempDir,
    // Last: the servers' tasks run on it.
    _rt: Runtime,
}

pub fn proto_fx() -> ProtoFx {
    proto_fx_with(&[])
}

pub fn proto_fx_with(extra: &[Request]) -> ProtoFx {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let gql = rt.block_on(graphql_server());
    let wss = rt.block_on(ws_server());
    let dir = tempfile::tempdir().unwrap();
    let (root, ids) = write_proto(dir.path(), &gql.base, &wss.host, extra);
    let h = app();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    ProtoFx {
        h,
        gql,
        wss,
        ids,
        root,
        _dir: dir,
        _rt: rt,
    }
}

impl ProtoFx {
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
}

// ---------------------------------------------------------------- events

/// Payloads of `event` delivered to the listeners of window `w`.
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

    /// Events of `type`.
    pub fn of(&self, ty: &str) -> Vec<Value> {
        self.all().into_iter().filter(|v| v["type"] == ty).collect()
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
