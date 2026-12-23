//! Mock server workspaces for this module: a temp workspace created on an engine (so
//! trusted, watched) with the `MOCK_USERS*` texts copied into `specs/`, scenario E (the
//! generated `Users API` collection with three saved examples, saved from a local
//! fixture server), a raw HTTP/1.1 client on `tokio::net::TcpStream` (keep-alive and
//! chunked bodies), `eventually`, refused-port checks and event waits.

#![allow(dead_code)]

use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, OwnWrites, SharedOptions,
};
use sendrook_mock::Mocks;
use sendrook_model::{
    Id, KeyValue, MockDef, MockEvent, MockHit, MockInfo, MockKnobs, MockSource, ParentRef,
    RequestEdit, RequestKind, ResponseRef, SyncPlan, TreeNode, Variable, Workspace,
    WorkspaceTemplate,
};
pub use sendrook_spec::fixture::{
    MOCK_USERS, MOCK_USERS_BROKEN, MOCK_USERS_V2, PETS_SWAGGER2, PETS_V1, USERS_SPEC,
};
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::Value;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, sleep, timeout};

pub const USERS: &str = "specs/users.yaml";
/// Upper bound of every awaited event or record.
pub const WAIT: Duration = Duration::from_secs(5);
/// Reloads and released ports happen within this long.
pub const BUDGET: Duration = Duration::from_secs(2);
/// Upper bound of one raw HTTP exchange.
const EXCHANGE: Duration = Duration::from_secs(10);

// ---------------------------------------------------------------- workspace

pub struct Fx {
    pub tmp: TempDir,
    pub root: PathBuf,
    /// Data dir (settings file), shared by the workspaces of one test.
    pub data: Arc<TempDir>,
    pub engine: Engine,
    pub mocks: Arc<Mocks>,
}

/// The mocks of `engine`, wired to hear of its own writes as the app and CLI do.
pub fn mocks_of(engine: &Engine) -> Arc<Mocks> {
    let mocks = Mocks::new();
    engine.set_own_writes(Some(Arc::clone(&mocks) as Arc<dyn OwnWrites>));
    mocks
}

/// Process state over `data` (settings file + data dir), an in-memory secret store.
pub fn shared(data: &Path) -> Arc<EngineShared> {
    let store = Arc::new(MemoryStore::default());
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store as Arc<dyn SecretStore>,
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    EngineShared::new(options).unwrap()
}

/// A new workspace `mock-api` with `specs` (path under the root, text) written to disk.
pub async fn fx(specs: &[(&str, &str)]) -> Fx {
    let data = Arc::new(tempfile::tempdir().unwrap());
    fx_on(shared(data.path()), data, "mock-api", specs).await
}

/// A new workspace `name` on the engine state `shared` (data dir `data`).
pub async fn fx_on(
    shared: Arc<EngineShared>,
    data: Arc<TempDir>,
    name: &str,
    specs: &[(&str, &str)],
) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(tmp.path()).unwrap().join(name);
    let engine = Engine::with_shared(shared);
    engine
        .create_workspace(&root, name, WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let fx = Fx {
        tmp,
        root,
        data,
        mocks: mocks_of(&engine),
        engine,
    };
    for (path, text) in specs {
        fx.put(path, text.as_bytes());
    }
    fx
}

/// `fx` with `specs/users.yaml` = `MOCK_USERS`.
pub async fn users() -> Fx {
    fx(&[(USERS, MOCK_USERS)]).await
}

impl Fx {
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes `bytes` to `rel`, as another program would.
    pub fn put(&self, rel: &str, bytes: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    /// The workspace as saved on disk.
    pub fn model(&self) -> Workspace {
        sendrook_workspace::open(&self.root).unwrap().workspace
    }

    /// The id of the first node named `name` (depth first).
    pub async fn id(&self, name: &str) -> Id {
        let tree = self.engine.tree().await.unwrap();
        node(&tree.nodes, name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .id
    }

    /// Same workspace on a new engine (same data dir); `edit` runs on disk between.
    pub async fn reopen(self, edit: impl FnOnce(&mut Workspace)) -> Fx {
        let Fx {
            tmp,
            root,
            data,
            engine: old,
            mocks,
        } = self;
        drop((old, mocks));
        let mut opened = sendrook_workspace::open(&root).unwrap();
        edit(&mut opened.workspace);
        sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
        let engine = Engine::with_shared(shared(data.path()));
        engine.open_workspace(&root).await.unwrap();
        Fx {
            tmp,
            root,
            data,
            mocks: mocks_of(&engine),
            engine,
        }
    }

    /// Generates the collection of `path` with every key of the preview.
    pub async fn generate(&self, path: &str) {
        let plan = self.engine.spec_sync_preview(path, None).await.unwrap();
        let vars = self.engine.environments().await.unwrap().revision;
        self.engine
            .spec_sync_commit(plan.id, include_all(&plan), vec![], vars)
            .await
            .unwrap();
    }

    /// Sets (or adds) variable `key` of container `id`.
    pub async fn set_var(&self, id: Id, key: &str, value: &str) {
        let config = self.engine.item_config(id).await.unwrap();
        let mut variables: Vec<Variable> = config
            .variables
            .into_iter()
            .filter(|v| v.key != key)
            .collect();
        variables.push(var(key, value));
        self.engine
            .set_item_config(id, variables, config.headers, config.auth, config.revision)
            .await
            .unwrap();
    }

    /// Starts `def`, panicking with the error code.
    pub async fn start(&self, def: MockDef) -> MockInfo {
        self.mocks
            .mock_start(&self.engine, def)
            .await
            .unwrap_or_else(|e| panic!("mock_start: {} {:?}", e.code(), e.args()))
    }

    /// Starts a mock of `specs/users.yaml` with `knobs`.
    pub async fn start_users(&self, knobs: MockKnobs) -> MockInfo {
        self.start(def(spec(USERS), knobs)).await
    }

    /// `mock_traffic(id)` once it holds at least `n` hits (within `WAIT`).
    pub async fn hits(&self, id: Id, n: usize) -> Vec<MockHit> {
        let (m, e) = (&self.mocks, &self.engine);
        eventually(WAIT, || async move {
            m.mock_traffic(e, id).ok().filter(|h| h.len() >= n)
        })
        .await
        .unwrap_or_else(|| panic!("fewer than {n} hits: {:?}", m.mock_traffic(e, id)))
    }

    /// Writes `port` as the saved port of mock `id` through the checked settings write.
    pub fn set_saved_port(&self, id: Id, port: u16) {
        let snap = self.engine.user_settings_snapshot();
        let mut settings = snap.settings;
        let saved = settings
            .mock_servers
            .iter_mut()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("no saved mock {id}"));
        saved.port = port;
        self.engine
            .set_user_settings_checked(settings, snap.revision)
            .unwrap();
    }
}

/// Every `add:`/`upd:`/`mov:` key of `plan`.
pub fn include_all(plan: &SyncPlan) -> Vec<String> {
    let added = plan.added.iter().map(|a| a.key.clone());
    let updated = plan.updated.iter().map(|u| u.key.clone());
    let moved = plan.moved.iter().map(|m| m.key.clone());
    added.chain(updated).chain(moved).collect()
}

// ---------------------------------------------------------------- mock defs

pub fn spec(path: &str) -> MockSource {
    MockSource::Spec { path: path.into() }
}

pub fn knobs(latency_ms: u32, error_rate: f64) -> MockKnobs {
    MockKnobs {
        latency_ms,
        error_rate,
    }
}

/// A new mock of `source` on a free port.
pub fn def(source: MockSource, knobs: MockKnobs) -> MockDef {
    MockDef {
        id: Id::new(),
        name: "Users mock".into(),
        source,
        port: 0,
        knobs,
        seed: None,
        collection: None,
    }
}

// ---------------------------------------------------------------- scenario E

/// Scenario E: `Users API` generated from `MOCK_USERS`, `List users` with query
/// `page=1` and example `page 1`, `Create user` with example `201 Created`, request
/// `Health` (not linked) with headers `X-Probe: on`, `Authorization: Bearer x` and
/// example `up`. The examples were saved from the fixture server at `base`, which keeps
/// running (the `baseUrl` of every collection made here points at it).
pub struct E {
    pub fx: Fx,
    pub base: String,
    pub collection: Id,
    pub list: Id,
    pub create: Id,
    pub health: Id,
    pub page1: Id,
    pub created: Id,
    pub up: Id,
}

pub async fn scenario_e() -> E {
    Box::pin(build_e()).await
}

async fn build_e() -> E {
    let fx = users().await;
    fx.generate(USERS).await;
    let base = fixture_server().await;
    let collection = fx.id("Users API").await;
    fx.set_var(collection, "baseUrl", &base).await;
    let (list, create) = (fx.id("List users").await, fx.id("Create user").await);
    let e = &fx.engine;
    e.edit_request(list, RequestEdit::Params(vec![kv("page", "1")]))
        .await
        .unwrap();
    e.save_request(list).await.unwrap();
    let health = add_request(
        &fx,
        collection,
        "Health",
        "{{baseUrl}}/health",
        vec![],
        vec![kv("X-Probe", "on"), kv("Authorization", "Bearer x")],
    )
    .await;
    let page1 = save_example(&fx, list, "page 1").await;
    let created = save_example(&fx, create, "201 Created").await;
    let up = save_example(&fx, health, "up").await;
    E {
        fx,
        base,
        collection,
        list,
        create,
        health,
        page1,
        created,
        up,
    }
}

impl E {
    /// A new collection `name` (not linked) whose `baseUrl` is the fixture server.
    pub async fn add_collection(&self, name: &str) -> Id {
        let (id, _) = self
            .fx
            .engine
            .create_item(
                ParentRef::Workspace,
                sendrook_model::NewItem::Collection,
                name,
                None,
            )
            .await
            .unwrap();
        self.fx.set_var(id, "baseUrl", &self.base).await;
        id
    }
}

/// A saved `GET` request `name` under collection `parent`.
pub async fn add_request(
    fx: &Fx,
    parent: Id,
    name: &str,
    url: &str,
    params: Vec<KeyValue>,
    headers: Vec<KeyValue>,
) -> Id {
    let e = &fx.engine;
    let (id, _) = e
        .create_request(ParentRef::Collection(parent), name, None, RequestKind::Http)
        .await
        .unwrap();
    e.edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    e.edit_request(id, RequestEdit::Params(params))
        .await
        .unwrap();
    e.edit_request(id, RequestEdit::Headers(headers))
        .await
        .unwrap();
    e.save_request(id).await.unwrap();
    id
}

/// Sends `request` once (a fresh tab) and saves the response as example `name`.
pub async fn save_example(fx: &Fx, request: Id, name: &str) -> Id {
    let tab = Id::new().to_string();
    let view = fx
        .engine
        .send_for_tab(&tab, request, Default::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("send: {}", e.code()))
        .expect("unexpected cancel");
    fx.engine
        .example_save(
            request,
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            name.into(),
            false,
        )
        .await
        .unwrap()
        .summary
        .id
}

/// The local server the scenario's examples are saved from: `GET /users` →
/// `[{"id":1,"name":"Page One"}]`, `POST /users` → 201 `{"id":9,"name":"Saved"}`,
/// `GET /health` → `text/plain` `ok`, anything else → `text/plain` `probe`.
pub async fn fixture_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(fixture_reply(stream));
        }
    });
    base
}

async fn fixture_reply(stream: TcpStream) {
    let mut conn = Conn {
        stream,
        buf: vec![],
    };
    let Ok((method, target)) = conn.request_head().await else {
        return;
    };
    let path = target.split('?').next().unwrap_or_default();
    let (status, ctype, body) = match (method.as_str(), path) {
        ("GET", "/users") => (
            "200 OK",
            "application/json",
            r#"[{"id":1,"name":"Page One"}]"#,
        ),
        ("POST", "/users") => (
            "201 Created",
            "application/json",
            r#"{"id":9,"name":"Saved"}"#,
        ),
        ("GET", "/health") => ("200 OK", "text/plain", "ok"),
        _ => ("200 OK", "text/plain", "probe"),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = conn.stream.write_all(reply.as_bytes()).await;
    let _ = conn.stream.shutdown().await;
}

// ---------------------------------------------------------------- raw HTTP client

/// One HTTP response as read off the wire.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    /// First value of header `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Every value of header `name`.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("body is not JSON ({e}): {}", self.text()))
    }

    /// The `code` of a JSON problem body, if any.
    pub fn code(&self) -> Option<String> {
        let body: Value = serde_json::from_slice(&self.body).ok()?;
        body["code"].as_str().map(str::to_owned)
    }
}

/// A raw HTTP/1.1 connection to `127.0.0.1`; responses are read by their framing
/// (`Content-Length`, chunked, or until close), so one connection carries many.
pub struct Conn {
    pub stream: TcpStream,
    buf: Vec<u8>,
}

impl Conn {
    pub async fn open(port: u16) -> Conn {
        Conn {
            stream: TcpStream::connect(("127.0.0.1", port)).await.unwrap(),
            buf: vec![],
        }
    }

    /// Writes `raw` as is, then reads one response.
    pub async fn send(&mut self, raw: &[u8]) -> Reply {
        self.stream.write_all(raw).await.unwrap();
        timeout(EXCHANGE, self.reply())
            .await
            .expect("no reply in time")
            .expect("reply read failed")
    }

    async fn fill(&mut self) -> io::Result<bool> {
        let mut chunk = [0u8; 16 * 1024];
        let n = self.stream.read(&mut chunk).await?;
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(n > 0)
    }

    async fn line(&mut self) -> io::Result<String> {
        loop {
            if let Some(i) = find(&self.buf, b"\r\n") {
                let line = String::from_utf8_lossy(&self.buf[..i]).into_owned();
                self.buf.drain(..i + 2);
                return Ok(line);
            }
            if !self.fill().await? {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }

    async fn head(&mut self) -> io::Result<(String, Vec<(String, String)>)> {
        let first = self.line().await?;
        let mut headers = vec![];
        loop {
            let line = self.line().await?;
            if line.is_empty() {
                return Ok((first, headers));
            }
            let (k, v) = line.split_once(':').unwrap_or((&line, ""));
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }

    async fn take(&mut self, n: usize) -> io::Result<Vec<u8>> {
        while self.buf.len() < n {
            if !self.fill().await? {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        Ok(self.buf.drain(..n).collect())
    }

    /// Request line `(method, target)` of an incoming request; its body is skipped.
    async fn request_head(&mut self) -> io::Result<(String, String)> {
        let (first, headers) = self.head().await?;
        let len = header_of(&headers, "content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        self.take(len).await?;
        let mut parts = first.split(' ');
        let method = parts.next().unwrap_or_default().to_string();
        let target = parts.next().unwrap_or_default().to_string();
        Ok((method, target))
    }

    async fn reply(&mut self) -> io::Result<Reply> {
        let (first, headers) = self.head().await?;
        let status: u16 = first
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("bad status line {first:?}"));
        let chunked = header_of(&headers, "transfer-encoding")
            .is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
        let body = if status < 200 || status == 204 || status == 304 {
            vec![]
        } else if chunked {
            let mut body = vec![];
            loop {
                let size = self.line().await?;
                let size = size.split(';').next().unwrap_or_default().trim();
                let size = usize::from_str_radix(size, 16).unwrap_or(0);
                if size == 0 {
                    while !self.line().await?.is_empty() {}
                    break body;
                }
                body.extend(self.take(size).await?);
                self.take(2).await?;
            }
        } else if let Some(len) = header_of(&headers, "content-length") {
            self.take(len.parse().unwrap()).await?
        } else {
            while self.fill().await? {}
            std::mem::take(&mut self.buf)
        };
        Ok(Reply {
            status,
            headers,
            body,
        })
    }
}

fn header_of<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The bytes of a request with `Content-Length` (when `body`) and the given headers.
pub fn raw_request(
    port: u16,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    close: bool,
) -> Vec<u8> {
    let mut head = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        head.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    if close {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    let mut raw = head.into_bytes();
    raw.extend_from_slice(body.unwrap_or_default());
    raw
}

/// Sends the raw request `raw` on a new connection and reads one response.
pub async fn exchange(port: u16, raw: &[u8]) -> Reply {
    Conn::open(port).await.send(raw).await
}

/// One request on its own connection.
pub async fn http(
    port: u16,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Reply {
    let mut conn = Conn::open(port).await;
    conn.send(&raw_request(port, method, target, headers, body, true))
        .await
}

pub async fn get(port: u16, target: &str) -> Reply {
    http(port, "GET", target, &[], None).await
}

pub async fn get_h(port: u16, target: &str, headers: &[(&str, &str)]) -> Reply {
    http(port, "GET", target, headers, None).await
}

/// Whether a connection to `127.0.0.1:port` is refused within `BUDGET`.
pub async fn refused(port: u16) -> bool {
    eventually(BUDGET, || async move {
        TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err()
            .then_some(())
    })
    .await
    .is_some()
}

/// A listener holding `127.0.0.1:<port>` (a free port) and that port.
pub fn taken_port() -> (std::net::TcpListener, u16) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    (l, port)
}

/// The port of `url` (`http://127.0.0.1:<port>`); `None` when it is not that shape.
pub fn loopback_port(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

// ---------------------------------------------------------------- waiting

/// Polls `probe` every 50 ms until it gives `Some` or `budget` runs out.
pub async fn eventually<T, F, Fut>(budget: Duration, mut probe: F) -> Option<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = Instant::now() + budget;
    loop {
        if let Some(v) = probe().await {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_millis(50)).await;
    }
}

/// The next mock event matching `pred` within `budget`.
pub async fn event_where(
    rx: &mut Receiver<MockEvent>,
    budget: Duration,
    mut pred: impl FnMut(&MockEvent) -> bool,
) -> MockEvent {
    let deadline = Instant::now() + budget;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(ev)) if pred(&ev) => return ev,
            Ok(Ok(_)) | Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("mock events closed"),
            Err(_) => panic!("no matching mock event within {budget:?}"),
        }
    }
}

/// The next `Changed` of mock `id` whose info matches `pred`, within `WAIT`.
pub async fn changed_where(
    rx: &mut Receiver<MockEvent>,
    id: Id,
    mut pred: impl FnMut(&MockInfo) -> bool,
) -> MockInfo {
    match event_where(
        rx,
        WAIT,
        |ev| matches!(ev, MockEvent::Changed { info } if info.id == id && pred(info)),
    )
    .await
    {
        MockEvent::Changed { info } => info,
        MockEvent::Traffic { .. } => unreachable!(),
    }
}

// ---------------------------------------------------------------- helpers

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

pub fn off(key: &str, value: &str) -> KeyValue {
    KeyValue {
        enabled: false,
        ..kv(key, value)
    }
}

pub fn var(key: &str, value: &str) -> Variable {
    serde_json::from_value(serde_json::json!({"key": key, "value": value})).unwrap()
}

/// Code and args of an engine error.
pub fn err(e: EngineError) -> (String, std::collections::BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

pub fn args(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub fn node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            node(&n.children, name)
        }
    })
}

/// Every file under `dir` (relative path → bytes), `.sendrook/` excluded.
pub fn files(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(rel, fs::read(&p).unwrap());
            }
        }
    }
    let mut out = Default::default();
    walk(dir, dir, &mut out);
    out
}

/// The problem body every 404 `mock.no_route` of `GET /v1/nope` carries.
pub fn no_route_nope() -> Value {
    serde_json::json!({
        "type": "about:blank",
        "title": "No route",
        "status": 404,
        "code": "mock.no_route",
        "detail": "GET /v1/nope"
    })
}
