//! Shared fixture of the server suite: machine E (memory secret store, settings at
//! `<tmp>/cfg/settings.json`), server S (`sendrook_test_support::ai::EchoServer`), hole
//! H (accepts, never answers), workspaces W (trusted), U (same shape, not trusted) and
//! optionally N (trusted, collection `Many` with `R000`…`R449`), the fake asker K, the
//! fake workspaces F, Toolbox X = `Toolbox::new(F, K, act)` and server A =
//! `McpServer::new(X, <memory store>, act)` applied enabled on a free port, with its
//! token T; raw HTTP R, modern request M(method, params) and the legacy handshake.

#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::BoxFuture;
use sendrook_mcp_server::{
    Activity, Decision, McpServer, PermissionAsk, PermissionAsker, Toolbox, Tools, Workspaces,
};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, McpServerSettings, NewItem, ParentRef, RawLang,
    RequestEdit, RequestKind, SecretScope, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::ai::EchoServer;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const SECRET: &str = "s3cret";
pub const HEADER_KEY: &str = "k-header-1";
pub const QUERY_KEY: &str = "k-query-1";
pub const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
pub const PEM_BODY: &str = "MIIBVQ";
pub const MODERN: &str = "2026-07-28";
pub const SUPPORTED: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];
pub const CLIENT: &str = "probe-client";
pub const TOKEN_KEY: &str = "sendrook/app/mcp_server/token";
/// Bound of every wait of the suite.
pub const WAIT: Duration = Duration::from_secs(5);

/// `text` holds none of the three typed or secret values.
pub fn assert_no_secret(text: &str) {
    for s in [SECRET, HEADER_KEY, QUERY_KEY] {
        assert!(!text.contains(s), "{s} in:\n{text}");
    }
}

pub fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{}: {e} {:?}", e.code(), e.args()))
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Polls `f` every 10 ms until it holds, at most `within`.
pub async fn until(what: &str, within: Duration, mut f: impl FnMut() -> bool) {
    let end = tokio::time::Instant::now() + within;
    while !f() {
        assert!(tokio::time::Instant::now() < end, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A port nothing listens on right now.
pub async fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap().port()
}

/// Settings `{enabled, port: 7731}`.
pub fn settings(enabled: bool) -> McpServerSettings {
    McpServerSettings {
        enabled,
        ..McpServerSettings::default()
    }
}

// ---------------------------------------------------------------- machine E

pub struct Machine {
    pub tmp: TempDir,
    pub base: PathBuf,
    shared: Arc<EngineShared>,
}

impl Machine {
    pub fn new() -> Machine {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "data"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        Machine {
            tmp,
            base,
            shared: EngineShared::new(options).unwrap(),
        }
    }

    pub fn engine(&self) -> Engine {
        Engine::with_shared(Arc::clone(&self.shared))
    }

    pub fn settings_file(&self) -> PathBuf {
        self.base.join("cfg/settings.json")
    }
}

// ---------------------------------------------------------------- workspaces

pub struct Shop {
    pub root: PathBuf,
    pub engine: Arc<Engine>,
    pub dev: Id,
    pub prod: Id,
    pub auth: Id,
    pub post_json: Id,
    pub echo: Id,
    pub get_uuid: Id,
    pub big: Id,
    pub png: Id,
    pub hang: Id,
    pub chat: Id,
}

fn var(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

fn credentialed(path: &str, body: String) -> Vec<RequestEdit> {
    vec![
        RequestEdit::Method("POST".into()),
        RequestEdit::Url(format!("{{{{base}}}}{path}?api_key={QUERY_KEY}")),
        RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
        RequestEdit::Auth(Auth::Bearer(BearerAuth {
            token: "{{token}}".into(),
            prefix: None,
            extra: Extra::new(),
        })),
        RequestEdit::Body(Body::Raw {
            lang: RawLang::Json,
            text: body,
            extra: Extra::new(),
        }),
    ]
}

fn get(url: String) -> Vec<RequestEdit> {
    vec![
        RequestEdit::Method("GET".into()),
        RequestEdit::Url(url),
        RequestEdit::Auth(Auth::None),
    ]
}

async fn add(e: &Engine, parent: ParentRef, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = must(e.create_item(parent, NewItem::Request, name, None).await);
    for edit in edits {
        must(e.edit_request(id, edit).await);
    }
    must(e.save_request(id).await);
    id
}

async fn env(e: &Engine, name: &str, vars: Vec<Variable>) -> Id {
    let revision = must(e.environments().await).revision;
    let snap = must(e.create_environment(name.into(), revision).await);
    let mut env = (snap.environments.into_iter())
        .find(|v| v.name == name)
        .unwrap();
    env.variables = vars;
    let id = env.id;
    must(e.save_environment(env, snap.revision).await);
    id
}

async fn open(m: &Machine, dir: &str, s_url: &str) -> (PathBuf, Engine, Id) {
    let root = m.base.join(dir);
    let e = m.engine();
    must(
        e.create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
            .await,
    );
    let dev = env(
        &e,
        "Dev",
        vec![var("base", s_url, false), var("token", "", true)],
    )
    .await;
    must(
        e.secret_set(
            SecretScope::Environment { id: dev },
            "token".into(),
            SECRET.into(),
        )
        .await,
    );
    (root, e, dev)
}

async fn trust(e: &Engine, trusted: bool) {
    let decision = match trusted {
        true => TrustDecision::Trust,
        false => TrustDecision::Revoke,
    };
    must(e.set_workspace_trust(decision).await);
}

/// Workspace `<E>/<dir>` of the `Shop` shape; `Hang` targets `hang_port`.
pub async fn shop(m: &Machine, dir: &str, s_url: &str, hang_port: u16, trusted: bool) -> Shop {
    let (root, e, dev) = open(m, dir, s_url).await;
    let prod = env(&e, "Prod", vec![var("base", "http://127.0.0.1:9", false)]).await;
    must(e.select_environment(Some(dev)).await);
    let (shop, _) = must(
        e.create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let (auth, _) = must(
        e.create_item(ParentRef::Collection(shop), NewItem::Folder, "Auth", None)
            .await,
    );
    let post_body = format!(
        r#"{{"name":"Sendrook","jwt":"{JWT}","key":"-----BEGIN PRIVATE KEY-----\n{PEM_BODY}\n-----END PRIVATE KEY-----"}}"#
    );
    let in_auth = ParentRef::Folder(auth);
    let post_json = add(&e, in_auth, "Post JSON", credentialed("/post", post_body)).await;
    let echo = add(
        &e,
        in_auth,
        "Echo",
        credentialed("/echo", r#"{"t":"{{token}}"}"#.into()),
    )
    .await;
    let in_shop = ParentRef::Collection(shop);
    let get_uuid = add(&e, in_shop, "Get uuid", get("{{base}}/uuid".into())).await;
    let big = add(&e, in_shop, "Big", get("{{base}}/big".into())).await;
    let png = add(&e, in_shop, "Png", get("{{base}}/png".into())).await;
    let hang = add(
        &e,
        in_shop,
        "Hang",
        get(format!("http://127.0.0.1:{hang_port}/")),
    )
    .await;
    let (chat, _) = must(
        e.create_request(in_shop, "Chat", None, RequestKind::Websocket)
            .await,
    );
    must(
        e.edit_request(chat, RequestEdit::Url("ws://127.0.0.1:9/".into()))
            .await,
    );
    must(e.save_request(chat).await);
    trust(&e, trusted).await;
    Shop {
        root,
        engine: Arc::new(e),
        dev,
        prod,
        auth,
        post_json,
        echo,
        get_uuid,
        big,
        png,
        hang,
        chat,
    }
}

/// Workspace N: trusted, collection `Many` with `R000`…`R449` (`GET {{base}}/uuid`).
pub async fn many(m: &Machine, s_url: &str) -> (PathBuf, Arc<Engine>) {
    let (root, e, dev) = open(m, "n", s_url).await;
    must(e.select_environment(Some(dev)).await);
    let (coll, _) = must(
        e.create_item(ParentRef::Workspace, NewItem::Collection, "Many", None)
            .await,
    );
    for i in 0..450 {
        let name = format!("R{i:03}");
        let (id, _) = must(
            e.create_item(ParentRef::Collection(coll), NewItem::Request, &name, None)
                .await,
        );
        must(
            e.edit_request(id, RequestEdit::Url("{{base}}/uuid".into()))
                .await,
        );
        must(e.save_request(id).await);
    }
    trust(&e, true).await;
    (root, Arc::new(e))
}

// ---------------------------------------------------------------- fakes

/// Fake workspaces F: `trusted()` is exactly the roots given, `open` their engine.
pub struct Ws(pub Mutex<Vec<(PathBuf, Arc<Engine>)>>);

impl Workspaces for Ws {
    fn trusted(&self) -> Vec<PathBuf> {
        let roots = self.0.lock().unwrap();
        roots.iter().map(|(r, _)| r.clone()).collect()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        let found = (self.0.lock().unwrap().iter())
            .find(|(r, _)| r == root)
            .map(|(_, e)| Arc::clone(e));
        let id = root.display().to_string();
        Box::pin(async move { found.ok_or(EngineError::McpServerNotFound { id }) })
    }
}

/// Fake asker K: answers from its script; past the script it waits for `answer` or
/// for the cancel of the call. Records every ask and whether a cancel fired.
pub struct Asker {
    script: Mutex<VecDeque<Decision>>,
    pub asks: Mutex<Vec<PermissionAsk>>,
    cancelled: AtomicBool,
    tx: tokio::sync::mpsc::UnboundedSender<Decision>,
    rx: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<Decision>>,
}

impl Asker {
    pub fn new(script: Vec<Decision>) -> Arc<Asker> {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        Arc::new(Asker {
            script: Mutex::new(script.into()),
            asks: Mutex::new(Vec::new()),
            cancelled: AtomicBool::new(false),
            tx,
            rx: tokio::sync::Mutex::new(rx),
        })
    }

    /// Replaces the script.
    pub fn script(&self, script: Vec<Decision>) {
        *self.script.lock().unwrap() = script.into();
    }

    /// Answers the ask waiting past the script.
    pub fn answer(&self, d: Decision) {
        self.tx.send(d).unwrap();
    }

    pub fn asks(&self) -> Vec<PermissionAsk> {
        self.asks.lock().unwrap().clone()
    }

    pub fn saw_cancel(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Waits until K holds `n` asks.
    pub async fn wait_asks(&self, n: usize) {
        until(&format!("{n} asks"), WAIT, || {
            self.asks.lock().unwrap().len() >= n
        })
        .await;
    }
}

impl PermissionAsker for Asker {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        Box::pin(async move {
            self.asks.lock().unwrap().push(ask);
            let next = self.script.lock().unwrap().pop_front();
            if let Some(d) = next {
                return d;
            }
            let mut rx = self.rx.lock().await;
            tokio::select! {
                d = rx.recv() => d.unwrap_or(Decision::Deny),
                _ = cancel.cancelled() => {
                    self.cancelled.store(true, Ordering::SeqCst);
                    Decision::Deny
                }
            }
        })
    }
}

// ---------------------------------------------------------------- the fixture

pub struct Fx {
    pub m: Machine,
    pub s: EchoServer,
    pub hole: u16,
    pub w: Shop,
    pub u: Shop,
    pub n: Option<(PathBuf, Arc<Engine>)>,
    pub k: Arc<Asker>,
    pub ws: Arc<Ws>,
    pub act: Arc<Activity>,
    pub tools: Arc<dyn Tools>,
    pub store: Arc<MemoryStore>,
    pub server: Arc<McpServer>,
    pub port: u16,
    pub token: String,
}

/// Hole H: a loopback listener that accepts and never answers.
pub async fn hole() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((s, _)) = l.accept().await {
            held.push(s);
        }
    });
    port
}

impl Fx {
    /// W and U, K with `script`, server A running.
    pub async fn start(script: Vec<Decision>) -> Fx {
        Fx::build(script, false).await
    }

    /// As `start`, plus workspace N (F trusts W, U, N in that order).
    pub async fn with_n(script: Vec<Decision>) -> Fx {
        Fx::build(script, true).await
    }

    async fn build(script: Vec<Decision>, with_n: bool) -> Fx {
        let s = EchoServer::start().await;
        let hole = hole().await;
        let m = Machine::new();
        let w = shop(&m, "w", &s.url(), hole, true).await;
        let u = shop(&m, "u", &s.url(), hole, false).await;
        let n = match with_n {
            true => Some(many(&m, &s.url()).await),
            false => None,
        };
        let mut roots = vec![
            (w.root.clone(), Arc::clone(&w.engine)),
            (u.root.clone(), Arc::clone(&u.engine)),
        ];
        roots.extend(n.clone());
        let ws = Arc::new(Ws(Mutex::new(roots)));
        let k = Asker::new(script);
        let act = Arc::new(Activity::new());
        let tools: Arc<dyn Tools> = Arc::new(Toolbox::new(
            Arc::clone(&ws) as Arc<dyn Workspaces>,
            Arc::clone(&k) as Arc<dyn PermissionAsker>,
            Arc::clone(&act),
        ));
        let store = Arc::new(MemoryStore::default());
        let server = McpServer::new(
            Arc::clone(&tools),
            Arc::clone(&store) as Arc<dyn SecretStore>,
            Arc::clone(&act),
        );
        let status = server.apply(&settings(true), Some(0)).await;
        let addr = status.addr.clone().expect("server A listening");
        let port = addr.strip_prefix("127.0.0.1:").unwrap().parse().unwrap();
        assert_ne!(port, 0);
        let token = must(server.token().await);
        Fx {
            m,
            s,
            hole,
            w,
            u,
            n,
            k,
            ws,
            act,
            tools,
            store,
            server,
            port,
            token,
        }
    }

    pub fn n_root(&self) -> PathBuf {
        self.n.as_ref().expect("workspace N").0.clone()
    }

    /// `{workspace: W, request_id: id}`.
    pub fn on_w(&self, id: Id) -> Value {
        json!({"workspace": self.w.root, "request_id": id.to_string()})
    }

    /// A raw request with the default headers (Host, Bearer T, JSON content, Accept).
    pub fn req(&self, method: &str, path: &str) -> Req {
        Req {
            method: method.into(),
            path: path.into(),
            headers: vec![
                ("Host".into(), format!("127.0.0.1:{}", self.port)),
                ("Authorization".into(), format!("Bearer {}", self.token)),
                ("Content-Type".into(), "application/json".into()),
                (
                    "Accept".into(),
                    "application/json, text/event-stream".into(),
                ),
            ],
            body: Vec::new(),
        }
    }

    /// `POST /mcp` with `body` and the default headers.
    pub fn post(&self, body: &Value) -> Req {
        self.req("POST", "/mcp").body(body.to_string())
    }

    /// Request M(method, params) of the modern era, id 1.
    pub fn modern(&self, method: &str, params: Value) -> Req {
        let mut req = self
            .post(&modern_body(1, method, params.clone()))
            .set("MCP-Protocol-Version", MODERN)
            .set("Mcp-Method", method);
        if method == "tools/call" {
            req = req.set("Mcp-Name", params["name"].as_str().unwrap());
        }
        req
    }

    pub async fn send(&self, req: Req) -> Resp {
        send(self.port, req).await
    }

    /// "Call tool t(args)" in the modern era: the JSON-RPC `result`.
    pub async fn call(&self, tool: &str, arguments: Value) -> Value {
        let r = self
            .send(self.modern("tools/call", json!({"name": tool, "arguments": arguments})))
            .await;
        assert_eq!(r.status, 200, "{tool}: {}", r.text());
        let v = r.json();
        assert!(v.get("error").is_none(), "{tool}: {v}");
        v["result"].clone()
    }

    /// The `structuredContent` of a successful call.
    pub async fn call_ok(&self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments).await;
        assert_ne!(result["isError"], json!(true), "{tool}: {result}");
        result["structuredContent"].clone()
    }

    /// The `initialize` of version `v` from `client`: the session id.
    pub async fn initialize(&self, v: &str, client: &str) -> (Resp, Option<String>) {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": v, "capabilities": {},
            "clientInfo": {"name": client, "version": "1"}}});
        let r = self.send(self.post(&body)).await;
        let sid = r.header("mcp-session-id").map(str::to_owned);
        (r, sid)
    }

    /// Legacy L(v): `initialize` then `notifications/initialized`; the session id.
    pub async fn legacy(&self, v: &str) -> String {
        let (r, sid) = self.initialize(v, CLIENT).await;
        assert_eq!(r.status, 200, "{}", r.text());
        let sid = sid.expect("Mcp-Session-Id");
        let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        let r = self.send(self.in_session(&sid, v, &note)).await;
        assert_eq!(r.status, 202, "{}", r.text());
        sid
    }

    /// `body` in session `sid` of version `v`.
    pub fn in_session(&self, sid: &str, v: &str, body: &Value) -> Req {
        self.post(body)
            .set("Mcp-Session-Id", sid)
            .set("MCP-Protocol-Version", v)
    }
}

/// The body of M(method, params).
pub fn modern_body(id: u64, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": CLIENT, "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// `tools/call {name, arguments}` body of the legacy era.
pub fn legacy_call(id: u64, tool: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": tool, "arguments": arguments}})
}

/// The code of an `isError` result.
pub fn error_code(result: &Value) -> String {
    assert_eq!(result["isError"], json!(true), "not an error: {result}");
    result["structuredContent"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

// ---------------------------------------------------------------- raw HTTP R

#[derive(Debug, Clone)]
pub struct Req {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    /// Sets header `name` (replacing one of any case).
    pub fn set(mut self, name: &str, value: &str) -> Req {
        self = self.without(name);
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn without(mut self, name: &str) -> Req {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Req {
        self.body = body.into();
        self
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut head = format!("{} {} HTTP/1.1\r\n", self.method, self.path);
        for (n, v) in &self.headers {
            head.push_str(&format!("{n}: {v}\r\n"));
        }
        head.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

#[derive(Debug, Clone)]
pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn header(&self, name: &str) -> Option<&str> {
        (self.headers.iter())
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {} {}", self.status, self.text()))
    }
}

/// Sends `req` to `127.0.0.1:<port>` and reads the answer until the server closes.
pub async fn send(port: u16, req: Req) -> Resp {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(&req.bytes()).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut raw))
        .await
        .expect("answer in time")
        .unwrap();
    parse(&raw)
}

pub fn parse(raw: &[u8]) -> Resp {
    let split = (raw.windows(4))
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no head: {}", String::from_utf8_lossy(raw)));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let mut body = raw[split + 4..].to_vec();
    let chunked = (headers.iter())
        .any(|(n, v)| n.eq_ignore_ascii_case("transfer-encoding") && v.contains("chunked"));
    if chunked {
        body = unchunk(&body);
    }
    Resp {
        status,
        headers,
        body,
    }
}

fn unchunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(eol) = b.windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&b[..eol]).trim(), 16).unwrap();
        if size == 0 {
            break;
        }
        out.extend_from_slice(&b[eol + 2..eol + 2 + size]);
        b = &b[eol + 2 + size + 2..];
    }
    out
}
