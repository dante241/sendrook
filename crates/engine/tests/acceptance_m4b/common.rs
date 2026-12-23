//! Shared fixtures of the M4B engine suite ("Fixture chung"): workspace `cv-api`
//! (collection `Auth` → `Login`, `Me`, `Refresh token`; environment `Development` with
//! `baseUrl` and the secret rows `token`, `password`), workspace `billing`, a recording
//! localhost HTTP server, an in-memory secret store, a temporary data dir and settings
//! file, store entry builders with an explicit clock (`now_ms`), a history store whose
//! `insert` can fail or wait on demand, a fake Trash bin and byte scans of the
//! `history.sqlite*` files.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, SharedOptions, WorkspaceRegistry,
};
use sendrook_model::{
    Auth, BearerAuth, Body, Collection, Diagnostic, Environment, Extra, HistoryBody, HistoryCursor,
    HistoryEntry, HistoryOutcome, HistoryPage, HistoryQuery, HistorySettings, HistoryStats,
    HistorySummary, Id, Item, KeyValue, RawLang, Request, RequestSettings, ResponseView,
    SecretScope, SendContext, Variable, Workspace,
};
use sendrook_storage::DataDirFs;
use sendrook_storage::{History, HistoryStore, NewEntry, StoreError, StoredBody};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_workspace::{FileIndex, TrashBin};
use tempfile::TempDir;

pub const TOKEN: &str = "s3cr3t-abc123";
pub const PASSWORD: &str = "hunter2-pass";
pub const ACCESS: &str = "eyJhbGciOi.payload.sig";
pub const LOGIN_REPLY: &str =
    r#"{"access_token":"eyJhbGciOi.payload.sig","token_type":"Bearer","expires_in":900}"#;
pub const MIB: usize = 1024 * 1024;
pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;

// ---------------------------------------------------------------- builders

pub fn var(key: &str, value: &str) -> Variable {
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

/// A `secret: true` row: the file never holds its value.
pub fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

/// A `prompt: true` row (asked at send time).
pub fn prompt_var(key: &str) -> Variable {
    Variable {
        prompt: true,
        ..var(key, "")
    }
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn request(name: &str, method: &str, url: &str) -> Request {
    Request {
        kind: Default::default(),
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

pub fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

pub fn collection(name: &str, items: Vec<Item>) -> Collection {
    Collection {
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items,
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn environment(name: &str, variables: Vec<Variable>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        variables,
        color: None,
        extra: Extra::new(),
    }
}

pub fn workspace(name: &str, collections: Vec<Collection>) -> Workspace {
    Workspace {
        id: Id::new(),
        name: name.into(),
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        default_env: None,
        collections,
        examples: Default::default(),
        variables: vec![],
        environments: vec![],
        extra: Extra::new(),
    }
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
}

/// Ids of workspace `cv-api`.
#[derive(Clone, Copy, Debug)]
pub struct CvApi {
    pub workspace: Id,
    pub auth: Id,
    pub login: Id,
    pub me: Id,
    pub refresh: Id,
    pub dev: Id,
}

/// `cv-api`: `Auth` → `Login` (POST JSON with `{{password}}`), `Me` (`Authorization:
/// Bearer {{token}}`), `Refresh token` (`?token={{token}}`), then `extra` requests;
/// `Development` with `baseUrl` = `base` and the secret rows `token`, `password`.
pub fn cv_api(base: &str, extra: Vec<Request>) -> (Workspace, CvApi) {
    let mut login = request("Login", "POST", "{{baseUrl}}/auth/login");
    login.headers = vec![kv("Content-Type", "application/json")];
    login.body = Body::raw(RawLang::Json, r#"{"user":"ann","password":"{{password}}"}"#);
    let mut me = request("Me", "GET", "{{baseUrl}}/me");
    me.headers = vec![kv("Authorization", "Bearer {{token}}")];
    let mut refresh = request(
        "Refresh token",
        "POST",
        "{{baseUrl}}/auth/refresh_token?token={{token}}",
    );
    refresh.params = vec![kv("token", "{{token}}")];
    let (login_id, me_id, refresh_id) = (login.id, me.id, refresh.id);
    let mut items = vec![
        Item::Request(login),
        Item::Request(me),
        Item::Request(refresh),
    ];
    items.extend(extra.into_iter().map(Item::Request));
    let auth = collection("Auth", items);
    let auth_id = auth.id;
    let mut ws = workspace("cv-api", vec![auth]);
    let dev = environment(
        "Development",
        vec![
            var("baseUrl", base),
            secret_var("token"),
            secret_var("password"),
        ],
    );
    let dev_id = dev.id;
    ws.environments = vec![dev];
    let ids = CvApi {
        workspace: ws.id,
        auth: auth_id,
        login: login_id,
        me: me_id,
        refresh: refresh_id,
        dev: dev_id,
    };
    (ws, ids)
}

/// `billing`: one collection `Billing` → `Invoices` (`GET <base>/billing/token-invoices`).
pub fn billing(base: &str) -> (Workspace, Id) {
    let invoices = request("Invoices", "GET", &format!("{base}/billing/token-invoices"));
    let id = invoices.id;
    let ws = workspace(
        "billing",
        vec![collection("Billing", vec![Item::Request(invoices)])],
    );
    (ws, id)
}

// ---------------------------------------------------------------- local server

/// One received request.
#[derive(Clone, Debug)]
pub struct Hit {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Hit {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl Reply {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            headers: vec![],
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    pub fn json(status: u16, body: &str) -> Reply {
        Reply::new(status, body).header("Content-Type", "application/json")
    }

    pub fn header(mut self, k: &str, v: &str) -> Reply {
        self.headers.push((k.into(), v.into()));
        self
    }

    pub fn delayed(mut self, d: Duration) -> Reply {
        self.delay = d;
        self
    }
}

/// The fixture routes: `/auth/login` → 200 token JSON, `/me` → 200 `{"id":42}`,
/// `/auth/refresh_token` → 401, anything else → 200 `ok`.
pub fn fixture_route(hit: &Hit) -> Reply {
    match hit.path() {
        "/auth/login" => Reply::json(200, LOGIN_REPLY),
        "/me" => Reply::json(200, r#"{"id":42}"#),
        "/auth/refresh_token" => Reply::json(401, r#"{"error":"expired"}"#),
        _ => Reply::new(200, "ok").header("Content-Type", "text/plain"),
    }
}

type Route = Arc<dyn Fn(&Hit) -> Reply + Send + Sync>;

/// Localhost HTTP/1.1 server answering with `route` and recording every request.
pub struct Server {
    pub base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    pub fn fixture() -> Server {
        Server::with(fixture_route)
    }

    pub fn with(route: impl Fn(&Hit) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let (rec, route): (_, Route) = (hits.clone(), Arc::new(route));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let (rec, route) = (rec.clone(), route.clone());
                thread::spawn(move || serve_one(stream, &rec, &*route));
            }
        });
        Server { base, hits }
    }

    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn paths(&self) -> Vec<String> {
        self.hits().iter().map(|h| h.path().to_string()).collect()
    }
}

fn serve_one(
    mut stream: TcpStream,
    rec: &Mutex<Vec<Hit>>,
    route: &(dyn Fn(&Hit) -> Reply + Send + Sync),
) {
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let hit = loop {
        if let Some(hit) = parse(&buf) {
            break hit;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    rec.lock().unwrap().push(hit.clone());
    let reply = route(&hit);
    if !reply.delay.is_zero() {
        thread::sleep(reply.delay);
    }
    let mut head = format!("HTTP/1.1 {} Status\r\n", reply.status);
    for (k, v) in &reply.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        reply.body.len()
    ));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
    let _ = stream.flush();
}

fn parse(buf: &[u8]) -> Option<Hit> {
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or_default().to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let len = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    if buf.len() < end + 4 + len {
        return None;
    }
    let mut parts = first.split(' ');
    Some(Hit {
        method: parts.next().unwrap_or_default().to_string(),
        target: parts.next().unwrap_or("/").to_string(),
        headers,
        body: buf[end + 4..end + 4 + len].to_vec(),
    })
}

/// A base URL where nothing listens.
pub fn dead_base() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}")
}

// ---------------------------------------------------------------- engines

pub fn secrets() -> Arc<MemoryStore> {
    Arc::new(MemoryStore::default())
}

/// Options with the in-memory secret store and `data` as data dir (settings file inside).
pub fn opts(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

pub fn query(text: Option<&str>) -> HistoryQuery {
    HistoryQuery {
        text: text.map(str::to_string),
        request_id: None,
        before: None,
        limit: 200,
    }
}

pub fn err_code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_string(),
    }
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

/// An open `cv-api` (plus whatever `extra` requests) on disk with the engine holding it,
/// `Development` selected and both secrets in the store.
pub struct Fx {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub engine: Engine,
    pub ids: CvApi,
    pub ws: Workspace,
}

impl Fx {
    pub async fn open(base: &str) -> Fx {
        Fx::build(base, vec![], None, tempfile::tempdir().unwrap()).await
    }

    pub async fn open_extra(base: &str, extra: Vec<Request>) -> Fx {
        Fx::build(base, extra, None, tempfile::tempdir().unwrap()).await
    }

    /// With `history` injected through `Engine::with_history_store`.
    pub async fn open_store(base: &str, history: Arc<dyn HistoryStore>) -> Fx {
        Fx::build(base, vec![], Some(history), tempfile::tempdir().unwrap()).await
    }

    /// `(ws, ids)` (from [`cv_api`]) on a data dir the test prepared (e.g. a
    /// `history.sqlite` already there).
    pub async fn open_in(ws: (Workspace, CvApi), data: TempDir) -> Fx {
        Fx::build_ws(ws, None, data).await
    }

    pub async fn build(
        base: &str,
        extra: Vec<Request>,
        history: Option<Arc<dyn HistoryStore>>,
        data: TempDir,
    ) -> Fx {
        Fx::build_ws(cv_api(base, extra), history, data).await
    }

    pub async fn build_ws(
        (ws, ids): (Workspace, CvApi),
        history: Option<Arc<dyn HistoryStore>>,
        data: TempDir,
    ) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &ws);
        let store = secrets();
        let mut engine = Engine::with_shared(EngineShared::new(opts(&store, data.path())).unwrap());
        if let Some(history) = history {
            engine = engine.with_history_store(history);
        }
        engine.open_workspace(dir.path()).await.unwrap();
        engine.select_environment(Some(ids.dev)).await.unwrap();
        for (key, value) in [("token", TOKEN), ("password", PASSWORD)] {
            let env = SecretScope::Environment { id: ids.dev };
            engine
                .secret_set(env, key.into(), value.into())
                .await
                .unwrap();
        }
        Fx {
            dir,
            data,
            store,
            engine,
            ids,
            ws,
        }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn db(&self) -> PathBuf {
        self.data.path().join("history.sqlite")
    }

    /// Sends `id` from tab `tab`.
    pub async fn send_tab(&self, tab: &str, id: Id) -> Result<Option<ResponseView>, EngineError> {
        self.engine
            .send_for_tab(tab, id, SendContext::default(), CancellationToken::new())
            .await
    }

    /// Sends `id` from a fresh tab, expects a completed exchange; returns (tab, view).
    pub async fn send(&self, id: Id) -> (String, ResponseView) {
        let tab = Id::new().to_string();
        let view = self
            .send_tab(&tab, id)
            .await
            .unwrap_or_else(|e| panic!("send: {}", e.code()))
            .expect("unexpected cancel");
        (tab, view)
    }

    pub async fn idle(&self) {
        self.engine.history_idle().await;
    }

    /// Every entry of the engine's workspace, newest first (after the pending writes).
    pub async fn all(&self) -> Vec<HistorySummary> {
        self.idle().await;
        list_all(&self.engine, None).await
    }

    /// The single entry of `request` (newest when several).
    pub async fn entry_of(&self, request: Id) -> HistorySummary {
        self.all()
            .await
            .into_iter()
            .find(|e| e.request_id == request)
            .unwrap_or_else(|| panic!("no history entry for {request}"))
    }

    pub async fn full(&self, request: Id) -> HistoryEntry {
        let id = self.entry_of(request).await.id;
        self.engine.history_get(id).await.unwrap()
    }

    /// Opens workspace `billing` on the same engine state; returns its engine and request.
    pub async fn billing(&self, base: &str) -> (Engine, Id, TempDir) {
        let (ws, invoices) = billing(base);
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &ws);
        let engine = Engine::with_shared(self.engine.shared().clone());
        engine.open_workspace(dir.path()).await.unwrap();
        (engine, invoices, dir)
    }
}

/// Every page of `history_list` with `text`, newest first.
pub async fn list_all(engine: &Engine, text: Option<&str>) -> Vec<HistorySummary> {
    let mut out = vec![];
    let mut before: Option<HistoryCursor> = None;
    loop {
        let page: HistoryPage = engine
            .history_list(HistoryQuery {
                before: before.take(),
                ..query(text)
            })
            .await
            .unwrap_or_else(|e| panic!("history_list: {}", e.code()));
        out.extend(page.entries);
        before = page.next;
        if before.is_none() {
            return out;
        }
    }
}

/// Body text of a response held under viewer/tab `view` (raw lines joined with `\n`).
pub async fn view_text(engine: &Engine, view: &str) -> String {
    engine
        .response_text(view, sendrook_model::TextMode::Raw, 0, 100_000)
        .await
        .unwrap()
        .lines
        .join("\n")
}

// ---------------------------------------------------------------- store entries

/// A completed entry of `request` in `workspace`, started at `started` (Unix ms), whose
/// URL is `url`.
pub fn entry(workspace: Id, request: Id, name: &str, url: &str, started: i64) -> NewEntry {
    let mut req = self::request(name, "GET", url);
    req.id = request;
    NewEntry {
        id: Id::new(),
        workspace_id: workspace,
        request_id: request,
        request_name: name.into(),
        environment_id: None,
        environment_name: None,
        started_unix_ms: started,
        elapsed_us: Some(1_000),
        method: "GET".into(),
        url: url.into(),
        outcome: HistoryOutcome::Completed,
        status: Some(200),
        reason: Some("OK".into()),
        error_code: None,
        body_len: 0,
        truncated: false,
        redacted: false,
        parent_id: None,
        request: req,
        sent: None,
        request_body: HistoryBody::None,
        response: None,
        body: None,
        warnings: vec![],
        tests: vec![],
        script_logs: vec![],
        search_headers: String::new(),
    }
}

pub fn limits() -> HistorySettings {
    HistorySettings::default()
}

/// Inserts `n` entries in `workspace`, each of its own request (so the per-request cap
/// never applies), one second apart ending at `end`; returns their ids, oldest first.
pub fn seed(h: &History, workspace: Id, n: usize, end: i64) -> Vec<Id> {
    let mut ids = vec![];
    for i in 0..n {
        let started = end - (n - 1 - i) as i64 * 1_000;
        let e = entry(
            workspace,
            Id::new(),
            "Seed",
            &format!("http://h/seed/{i}"),
            started,
        );
        ids.push(e.id);
        h.insert(e, &limits(), started).unwrap();
    }
    ids
}

// ---------------------------------------------------------------- injected store

/// `History::memory()` whose `insert` fails while `fail` is set and waits while `gate`
/// is closed; every other method passes through.
pub struct FlakyStore {
    pub inner: History,
    pub fail: AtomicBool,
    gate: Mutex<bool>,
    opened: Condvar,
}

impl FlakyStore {
    pub fn new(fail: bool) -> Arc<FlakyStore> {
        Arc::new(FlakyStore {
            inner: History::memory().unwrap(),
            fail: AtomicBool::new(fail),
            gate: Mutex::new(true),
            opened: Condvar::new(),
        })
    }

    pub fn close_gate(&self) {
        *self.gate.lock().unwrap() = false;
    }

    pub fn open_gate(&self) {
        *self.gate.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

/// A real `StoreError`: opening a directory as a database fails.
pub fn store_error() -> StoreError {
    let dir = tempfile::tempdir().unwrap();
    match History::open(dir.path()) {
        Ok(_) => panic!("opening a directory as history.sqlite succeeded"),
        Err(e) => e,
    }
}

impl HistoryStore for FlakyStore {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
        let mut open = self.gate.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
        drop(open);
        if self.fail.load(Ordering::SeqCst) {
            return Err(store_error());
        }
        self.inner.insert(entry, limits, now_ms)
    }

    fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError> {
        self.inner.list(workspace_id, query)
    }

    fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError> {
        self.inner.get(id)
    }

    fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError> {
        self.inner.body(id)
    }

    fn delete(&self, ids: &[Id]) -> Result<u64, StoreError> {
        self.inner.delete(ids)
    }

    fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError> {
        self.inner.clear(workspace_id)
    }

    fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError> {
        self.inner.prune(now_ms, limits)
    }

    fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError> {
        self.inner.stats(workspace_id)
    }

    fn count(&self) -> Result<u64, StoreError> {
        self.inner.count()
    }

    fn backup_to(&self, path: &Path) -> Result<(), StoreError> {
        self.inner.backup_to(path)
    }

    fn revision(&self) -> u64 {
        self.inner.revision()
    }
}

// ---------------------------------------------------------------- files

/// Every file under `dir` (relative, `/`-separated) with its bytes; `.sendrook/` excluded,
/// and SQLite's `-shm` index too: it holds no data (it is rebuilt from the WAL) and on
/// Windows it is locked against reading while a connection maps it, so whether it could
/// be read says nothing about what changed.
pub fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") || rel.ends_with("-shm") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(bytes) = fs::read(&path) {
                out.insert(rel, bytes);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// Bytes of `history.sqlite`, `-wal` and `-shm` in `data` (absent files are empty).
pub fn db_bytes(data: &Path) -> Vec<(String, Vec<u8>)> {
    ["history.sqlite", "history.sqlite-wal", "history.sqlite-shm"]
        .iter()
        .map(|n| (n.to_string(), fs::read(data.join(n)).unwrap_or_default()))
        .collect()
}

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// `PRAGMA user_version` read from the database header (big-endian u32 at offset 60).
pub fn user_version(path: &Path) -> i64 {
    let b = fs::read(path).unwrap();
    i64::from(u32::from_be_bytes([b[60], b[61], b[62], b[63]]))
}

/// Writes `PRAGMA user_version = v` straight into the header of a closed database.
pub fn set_user_version(path: &Path, v: u32) {
    let mut b = fs::read(path).unwrap();
    b[60..64].copy_from_slice(&v.to_be_bytes());
    fs::write(path, b).unwrap();
}

/// A closed `history.sqlite` at `path` holding one entry, then marked `user_version = v`.
pub fn newer_db(path: &Path, v: u32) {
    {
        let h = History::open(path).unwrap();
        let now = now_ms();
        h.insert(
            entry(Id::new(), Id::new(), "Old", "http://h/old", now),
            &limits(),
            now,
        )
        .unwrap();
    }
    set_user_version(path, v);
}

// ---------------------------------------------------------------- fake trash

/// A `TrashBin` that moves paths into its own temp dir, or fails when `fail` is set.
pub struct FakeBin {
    pub fail: AtomicBool,
    store: TempDir,
}

impl FakeBin {
    pub fn new(fail: bool) -> Arc<FakeBin> {
        Arc::new(FakeBin {
            fail: AtomicBool::new(fail),
            store: tempfile::tempdir().unwrap(),
        })
    }
}

impl TrashBin for FakeBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(io::Error::other("trash unavailable"));
        }
        for p in paths {
            // No separator and no character Windows refuses in a file name (a
            // canonical path there starts with `\\?\`).
            let name = p
                .to_string_lossy()
                .replace(['/', '\\', ':', '?', '*', '"', '<', '>', '|'], "_");
            fs::rename(p, self.store.path().join(name))?;
        }
        Ok(())
    }
}

/// A registry over a fresh engine state on `data` (settings file listing `recent`).
pub fn registry(store: &Arc<MemoryStore>, data: &Path, recent: &[&Path]) -> WorkspaceRegistry {
    registry_with(store, data, recent, None)
}

/// [`registry`] with `fs` injected as `SharedOptions.data_dir_fs`.
pub fn registry_with(
    store: &Arc<MemoryStore>,
    data: &Path,
    recent: &[&Path],
    fs: Option<Arc<dyn DataDirFs>>,
) -> WorkspaceRegistry {
    let recent: Vec<String> = recent.iter().map(|p| p.display().to_string()).collect();
    let settings = data.join("settings.json");
    if !settings.exists() {
        std::fs::write(
            &settings,
            serde_json::json!({ "recent_workspaces": recent }).to_string(),
        )
        .unwrap();
    }
    let options = SharedOptions {
        data_dir_fs: fs,
        ..opts(store, data)
    };
    WorkspaceRegistry::new(EngineShared::new(options).unwrap())
}

pub fn settings_json(data: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(data.join("settings.json")).unwrap()).unwrap()
}
