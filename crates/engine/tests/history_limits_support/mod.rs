//! Fixtures of `history_limits.rs`: the local fixture servers, the `cv-api` workspace,
//! an engine around it (optionally with an injected history store or a hand-edited
//! settings file), a prune-recording store and seeding/listing helpers.
//!
//! Everything talks to 127.0.0.1 only; data dirs and workspaces are temp dirs.

#[path = "../acceptance_m3b/common.rs"]
mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
pub use common::{Server, request};
use sendrook_engine::{CancellationToken, Engine, SharedOptions};
use sendrook_model::{
    Body, HistoryBody, HistoryCursor, HistoryEntry, HistoryOutcome, HistoryPage, HistoryQuery,
    HistorySettings, HistoryStats, HistorySummary, Id, Item, RawLang, Request, ResponseView,
    SendContext, Workspace,
};
use sendrook_storage::{History, HistoryStore, NewEntry, StoreError, StoredBody};
use tempfile::TempDir;
use tokio::sync::Notify;

const TOKEN: &str = "s3cr3t-abc123";
const PASSWORD: &str = "hunter2-pass";

/// `/auth/login` → token JSON, `/auth/refresh_token` → 401, `/me` → `{"id":42}` with
/// `X-Request-Id: 1`, `/echo` → `hello me`, anything else → `ok`.
fn fixture_route(hit: &Hit) -> Reply {
    match hit.path() {
        "/auth/login" => Reply::json(
            200,
            r#"{"access_token":"eyJhbGciOi.payload.sig","token_type":"Bearer","expires_in":900}"#,
        ),
        "/auth/refresh_token" => Reply::json(401, r#"{"error":"expired"}"#),
        "/me" => Reply::json(200, r#"{"id":42}"#).header("X-Request-Id", "1"),
        "/echo" => Reply::new(200, "hello me").header("Content-Type", "text/plain"),
        _ => Reply::new(200, "ok").header("Content-Type", "text/plain"),
    }
}

pub fn fixture() -> Server {
    serve(fixture_route)
}

/// `/slow` answers after 400 ms and signals `arrived` once its request is in; anything
/// else answers like [`fixture_route`].
pub fn slow_server(arrived: Arc<Notify>) -> Server {
    serve(move |hit| match hit.path() {
        "/slow" => {
            arrived.notify_one();
            Reply::new(200, "slow").delayed(Duration::from_millis(400))
        }
        _ => fixture_route(hit),
    })
}

#[derive(Clone, Copy)]
pub struct Ids {
    pub workspace: Id,
    pub me: Id,
    pub dev: Id,
}

/// `cv-api`: collection `Auth` → `Login` (POST JSON with `{{password}}`), `Me`
/// (`Authorization: Bearer {{token}}`), `Refresh token` (`?token={{token}}`), then
/// `extra`; environment `Development` with `baseUrl` = `base` and the secret rows
/// `token`, `password`.
fn cv_api(base: &str, extra: Vec<Request>) -> (Workspace, Ids) {
    let mut login = request("Login", "POST", "{{baseUrl}}/auth/login");
    login.body = Body::raw(RawLang::Json, r#"{"user":"ann","password":"{{password}}"}"#);
    let mut me = request("Me", "GET", "{{baseUrl}}/me");
    me.headers = vec![kv("Authorization", "Bearer {{token}}")];
    let mut refresh = request("Refresh token", "POST", "{{baseUrl}}/auth/refresh_token");
    refresh.params = vec![kv("token", "{{token}}")];
    let me_id = me.id;
    let mut items = vec![
        Item::Request(login),
        Item::Request(me),
        Item::Request(refresh),
    ];
    items.extend(extra.into_iter().map(Item::Request));
    let auth = collection("Auth", items);
    let dev = environment(
        "Development",
        vec![
            var("baseUrl", base),
            secret_var("token"),
            secret_var("password"),
        ],
    );
    let dev_id = dev.id;
    let ws = ws_env(vec![auth], dev);
    let ids = Ids {
        workspace: ws.id,
        me: me_id,
        dev: dev_id,
    };
    (ws, ids)
}

/// An open `cv-api` whose engine keeps its data in `data` (and reads `settings_path`
/// when given), `Development` selected and both secrets in the store.
pub struct Hx {
    _dir: TempDir,
    pub engine: Engine,
    pub ids: Ids,
    _data: TempDir,
}

impl Hx {
    pub async fn open_extra(base: &str, extra: Vec<Request>) -> Hx {
        let (ws, ids) = cv_api(base, extra);
        Hx::build_with(ws, ids, tempfile::tempdir().unwrap(), None, None).await
    }

    /// `cv-api` with `history` injected through `Engine::with_history_store`.
    pub async fn open_store(base: &str, history: Arc<dyn HistoryStore>) -> Hx {
        let (ws, ids) = cv_api(base, vec![]);
        Hx::build_with(ws, ids, tempfile::tempdir().unwrap(), Some(history), None).await
    }

    /// `cv-api` over a data dir already holding 3 entries in `history.sqlite` and a
    /// hand-written `settings.json` = `{"editor_font_size":15,"history":<history>}`.
    pub async fn open_settings_file(base: &str, history: serde_json::Value) -> Hx {
        let (ws, ids) = cv_api(base, vec![]);
        let home = tempfile::tempdir().unwrap();
        seed(
            &History::open(&home.path().join("history.sqlite")).unwrap(),
            ws.id,
            3,
        );
        let settings_path = home.path().join("settings.json");
        fs::write(
            &settings_path,
            serde_json::json!({ "editor_font_size": 15, "history": history }).to_string(),
        )
        .unwrap();
        Hx::build_with(ws, ids, home, None, Some(settings_path)).await
    }

    async fn build_with(
        ws: Workspace,
        ids: Ids,
        data: TempDir,
        history: Option<Arc<dyn HistoryStore>>,
        settings_path: Option<std::path::PathBuf>,
    ) -> Hx {
        let st = store();
        let env = ids.dev.to_string();
        put(&st, &store_key(ws.id, &env, "token"), TOKEN);
        put(&st, &store_key(ws.id, &env, "password"), PASSWORD);
        let options = SharedOptions {
            data_dir: Some(data.path().to_path_buf()),
            settings_path,
            ..opts(&st)
        };
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &ws);
        let mut engine = engine_opts(options);
        if let Some(history) = history {
            engine = engine.with_history_store(history);
        }
        engine.open_workspace(dir.path()).await.unwrap();
        engine.select_environment(Some(ids.dev)).await.unwrap();
        Hx {
            _dir: dir,
            engine,
            ids,
            _data: data,
        }
    }

    /// Sends `id` from a fresh tab, expects a completed exchange.
    pub async fn send(&self, id: Id) -> ResponseView {
        let tab = Id::new().to_string();
        self.engine
            .send_for_tab(&tab, id, SendContext::default(), CancellationToken::new())
            .await
            .unwrap_or_else(|e| panic!("send: {}", e.code()))
            .expect("unexpected cancel")
    }

    pub async fn idle(&self) {
        self.engine.history_idle().await;
    }

    /// Every entry of the engine's workspace, newest first (after the pending writes).
    pub async fn all(&self) -> Vec<HistorySummary> {
        self.idle().await;
        self.list().await
    }

    /// Every page of `history_list`, newest first, without waiting for pending writes.
    pub async fn list(&self) -> Vec<HistorySummary> {
        let mut out = vec![];
        let mut before: Option<HistoryCursor> = None;
        loop {
            let page = self
                .engine
                .history_list(HistoryQuery {
                    text: None,
                    request_id: None,
                    before: before.take(),
                    limit: 200,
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

    /// Edits the user settings through `set_user_settings_checked`.
    pub fn set_settings(
        &self,
        edit: impl FnOnce(&mut sendrook_model::UserSettings),
    ) -> Result<(), sendrook_engine::EngineError> {
        let snap = self.engine.user_settings_snapshot();
        let mut settings = snap.settings;
        edit(&mut settings);
        self.engine
            .set_user_settings_checked(settings, snap.revision)
            .map(|_| ())
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Inserts `n` completed entries (each of a request of its own) in `workspace`, one
/// second apart, the last one a second ago.
pub fn seed(history: &History, workspace: Id, n: usize) {
    let end = now_ms();
    for i in 0..n {
        let started = end - (n - i) as i64 * 1_000;
        history
            .insert(
                entry(workspace, i, started),
                &HistorySettings::default(),
                started,
            )
            .unwrap();
    }
}

/// Inserts `n` completed entries in `workspace`, all started in the same millisecond
/// `started`; returns their ids in insertion order.
pub fn seed_same_ms(history: &History, workspace: Id, n: usize, started: i64) -> Vec<Id> {
    (0..n)
        .map(|i| {
            let e = entry(workspace, i, started);
            let id = e.id;
            history
                .insert(e, &HistorySettings::default(), started)
                .unwrap();
            id
        })
        .collect()
}

/// A completed entry of a request of its own in `workspace`, started at `started`.
fn entry(workspace: Id, i: usize, started: i64) -> NewEntry {
    let url = format!("http://h/seed/{i}");
    let req = request("Seed", "GET", &url);
    NewEntry {
        id: Id::new(),
        workspace_id: workspace,
        request_id: req.id,
        request_name: "Seed".into(),
        environment_id: None,
        environment_name: None,
        started_unix_ms: started,
        elapsed_us: Some(1_000),
        method: "GET".into(),
        url,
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

pub fn names(entries: &[HistorySummary]) -> Vec<&str> {
    entries.iter().map(|e| e.request_name.as_str()).collect()
}

/// An in-memory store that records the thread each prune runs on.
pub struct PruneThreads {
    pub inner: History,
    pub threads: Mutex<Vec<ThreadId>>,
}

impl PruneThreads {
    pub fn new() -> Arc<PruneThreads> {
        Arc::new(PruneThreads {
            inner: History::memory().unwrap(),
            threads: Mutex::new(vec![]),
        })
    }
}

impl HistoryStore for PruneThreads {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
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
        self.threads.lock().unwrap().push(thread::current().id());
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
