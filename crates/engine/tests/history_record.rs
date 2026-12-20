//! Recording sends into the history database: what is written, what is skipped, how
//! secrets are masked, how bodies are cut, and how a failing store is reported.
//!
//! Records are read back after `history_idle()` through a second connection to
//! `<data_dir>/history.sqlite`, or through an injected store wrapping
//! `History::memory()`. Everything talks to 127.0.0.1 only.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::*;
use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, AuthPlacement, AwsSigV4Auth, Body, Diagnostic, Extra, HistoryBody, HistoryEntry,
    HistoryOutcome, HistoryPage, HistoryQuery, HistorySettings, HistoryStats, HistorySummary, Id,
    Item, JwtAlgorithm, JwtAuth, MultipartPart, OAuth1Auth, OAuth1Method, OAuth1Placement,
    OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, PartValue, RawLang, Request, ResponseView,
    SendContext, TextMode, Variable, Workspace,
};
use sendrook_storage::{History, HistoryStore, NewEntry, StoreError, StoredBody};
use tempfile::TempDir;

const TOKEN: &str = "s3cr3t-abc123";
const PASSWORD: &str = "hunter2-pass";
const JWT: &str = "eyJhbGciOi.payload.sig";
const MIB: usize = 1_048_576;

// ---------------------------------------------------------------- fixture

/// The auth server: login answers a JWT, `/me` an id, refresh is refused; anything
/// else answers `{"ok":true}`.
fn auth_server() -> Server {
    serve(|h| match h.path() {
        "/auth/login" => Reply::json(
            200,
            &format!(r#"{{"access_token":"{JWT}","token_type":"Bearer","expires_in":900}}"#),
        ),
        "/me" => Reply::json(200, r#"{"id":42}"#),
        "/auth/refresh_token" => Reply::json(401, r#"{"error":"expired"}"#),
        _ => Reply::json(200, r#"{"ok":true}"#),
    })
}

fn login(base: &str) -> Request {
    let mut r = request("Login", "POST", &format!("{base}/auth/login"));
    r.body = Body::raw(RawLang::Json, r#"{"user":"ann","password":"{{password}}"}"#);
    r
}

fn me(base: &str) -> Request {
    with_headers(
        request("Me", "GET", &format!("{base}/me")),
        &[("Authorization", "Bearer {{token}}")],
    )
}

fn refresh(base: &str) -> Request {
    request(
        "Refresh token",
        "POST",
        &format!("{base}/auth/refresh_token?token={{{{token}}}}"),
    )
}

/// Collection `Auth` with `reqs`, environment `Development` with secret `token` and
/// `password` plus `extra` rows.
fn auth_ws(reqs: Vec<Request>, extra: Vec<Variable>) -> Workspace {
    let mut rows = vec![secret_var("token"), secret_var("password")];
    rows.extend(extra);
    ws_env(
        vec![collection(
            "Auth",
            reqs.into_iter().map(Item::Request).collect(),
        )],
        environment("Development", rows),
    )
}

/// An open workspace whose engine keeps its data in `data`.
struct Rec {
    fx: Fx,
    data: TempDir,
    ws: Workspace,
}

impl Rec {
    fn engine(&self) -> &Engine {
        &self.fx.engine
    }

    fn db(&self) -> PathBuf {
        self.data.path().join("history.sqlite")
    }

    /// Sends `id` from tab `tab`.
    async fn send(
        &self,
        tab: &str,
        id: Id,
    ) -> Result<Option<ResponseView>, sendrook_engine::EngineError> {
        self.engine()
            .send_for_tab(tab, id, SendContext::default(), CancellationToken::new())
            .await
    }

    async fn idle(&self) {
        self.engine().history_idle().await;
    }

    /// A second connection to the engine's database.
    fn reader(&self) -> History {
        History::open(&self.db()).unwrap()
    }

    /// Every entry of the workspace, newest first.
    fn summaries(&self) -> Vec<HistorySummary> {
        page(&self.reader(), self.ws.id, None).entries
    }

    fn entry(&self, id: Id) -> HistoryEntry {
        self.reader().get(id).unwrap().expect("entry missing")
    }

    /// The only entry of request `request`.
    fn only_of(&self, request: Id) -> HistoryEntry {
        let list: Vec<HistorySummary> = self
            .summaries()
            .into_iter()
            .filter(|s| s.request_id == request)
            .collect();
        assert_eq!(list.len(), 1, "entries of the request: {list:?}");
        self.entry(list[0].id)
    }
}

fn page(store: &History, ws: Id, text: Option<&str>) -> HistoryPage {
    store
        .list(
            ws,
            &HistoryQuery {
                text: text.map(str::to_string),
                request_id: None,
                before: None,
                limit: 200,
            },
        )
        .unwrap()
}

/// Opens `ws` on an engine with a temp `data_dir` and the secret values in the store.
async fn open_rec(ws: Workspace) -> Rec {
    let st = store();
    let env = ws.environments[0].id.to_string();
    put(&st, &store_key(ws.id, &env, "token"), TOKEN);
    put(&st, &store_key(ws.id, &env, "password"), PASSWORD);
    let data = tempfile::tempdir().unwrap();
    let options = SharedOptions {
        data_dir: Some(data.path().to_path_buf()),
        ..opts(&st)
    };
    let fx = open(&ws, options).await;
    Rec { fx, data, ws }
}

fn id_of(ws: &Workspace, name: &str) -> Id {
    ws.collections[0]
        .items
        .iter()
        .find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r.id),
            _ => None,
        })
        .unwrap()
}

fn history_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("history.sqlite"))
        })
        .collect()
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn body_of(rec: &Rec, id: Id) -> StoredBody {
    rec.reader().body(id).unwrap().expect("no stored body")
}

fn json_body(rec: &Rec, id: Id) -> serde_json::Value {
    serde_json::from_slice(&body_of(rec, id).bytes).unwrap()
}

fn header<'a>(entry: &'a HistoryEntry, name: &str) -> &'a str {
    entry
        .sent
        .as_ref()
        .unwrap()
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
        .unwrap_or_else(|| panic!("no sent header {name}"))
}

fn template_header<'a>(entry: &'a HistoryEntry, name: &str) -> &'a str {
    entry
        .request
        .headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
        .unwrap_or_else(|| panic!("no template header {name}"))
}

// ---------------------------------------------------------------- injected store

/// Wraps an in-memory database; `insert` fails while `fail` is set.
struct Flaky {
    inner: History,
    fail: AtomicBool,
}

impl Flaky {
    fn new(fail: bool) -> Arc<Flaky> {
        Arc::new(Flaky {
            inner: History::memory().unwrap(),
            fail: AtomicBool::new(fail),
        })
    }
}

impl HistoryStore for Flaky {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(StoreError::Unavailable {
                reason: "disk gone".into(),
            });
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

fn write_failed(warnings: &[Diagnostic]) -> usize {
    warnings
        .iter()
        .filter(|w| w.code == "history.write_failed")
        .count()
}

// ---------------------------------------------------------------- recording

#[tokio::test]
async fn completed_send_from_tab_is_recorded_once() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![login(&srv.base)], vec![]);
    let rec = open_rec(ws.clone()).await;
    let id = id_of(&ws, "Login");

    let view = rec.send("t", id).await.unwrap().unwrap();
    assert_eq!(view.status, 200);
    rec.idle().await;

    assert!(rec.db().exists(), "history.sqlite is created in data_dir");
    let list = rec.summaries();
    assert_eq!(list.len(), 1, "{list:?}");
    let s = &list[0];
    assert_eq!(s.outcome, HistoryOutcome::Completed);
    assert_eq!(s.status, Some(200));
    assert_eq!(s.reason.as_deref(), Some("OK"), "{:?}", s.reason);
    assert_eq!(s.reason.as_deref(), Some(view.reason.as_str()));
    assert_eq!(s.request_id, id);
    assert_eq!(s.request_name, "Login");
    assert_eq!(s.workspace_id, ws.id);
    assert_eq!(s.environment_id, Some(ws.environments[0].id));
    assert_eq!(s.environment_name.as_deref(), Some("Development"));
    assert_eq!(s.method, "POST");
    assert_eq!(s.url, format!("{}/auth/login", srv.base));
    assert!(s.started_unix_ms > 0);
    assert!(s.elapsed_us.is_some_and(|us| us > 0), "{:?}", s.elapsed_us);
    assert_ne!(s.id, id, "the entry gets its own id");
}

#[tokio::test]
async fn two_sends_get_distinct_entry_ids() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let rec = open_rec(ws.clone()).await;
    let id = id_of(&ws, "Me");

    rec.send("t", id).await.unwrap();
    rec.send("t", id).await.unwrap();
    rec.idle().await;

    let list = rec.summaries();
    assert_eq!(list.len(), 2);
    assert_ne!(list[0].id, list[1].id);
    for s in &list {
        assert_eq!(s.id.to_string().len(), 26, "ULID text: {}", s.id);
    }
}

#[tokio::test]
async fn transport_failure_is_recorded_as_failed() {
    let _serial = crate::serial_guard();
    let ws = auth_ws(
        vec![request("Down", "GET", &format!("{}/x", dead_base()))],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let id = id_of(&ws, "Down");

    let _ = rec.send("t", id).await;
    rec.idle().await;

    let entry = rec.only_of(id);
    assert_eq!(entry.summary.outcome, HistoryOutcome::Failed);
    assert_eq!(entry.summary.status, None);
    assert_eq!(entry.summary.error_code.as_deref(), Some("http.connect"));
}

#[tokio::test]
async fn send_without_tab_is_not_recorded() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let rec = open_rec(ws.clone()).await;

    rec.fx.ok(id_of(&ws, "Me")).await;
    rec.idle().await;

    assert!(rec.summaries().is_empty());
}

#[tokio::test]
async fn cancelled_send_is_not_recorded() {
    let _serial = crate::serial_guard();
    let srv = serve(|_| Reply::ok().delayed(Duration::from_secs(3)));
    let ws = auth_ws(
        vec![request("Slow", "GET", &format!("{}/slow", srv.base))],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let cancel = CancellationToken::new();
    let later = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        later.cancel();
    });

    let got = rec
        .engine()
        .send_for_tab("t", id_of(&ws, "Slow"), SendContext::default(), cancel)
        .await
        .unwrap();
    assert!(got.is_none(), "the send was cancelled");
    rec.idle().await;

    assert!(rec.summaries().is_empty());
}

#[tokio::test]
async fn chained_dependency_is_not_recorded() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let chained = with_headers(
        request("Me", "GET", &format!("{}/me", srv.base)),
        &[(
            "Authorization",
            "Bearer {{response(\"Login\", \"missing\").body.access_token}}",
        )],
    );
    let ws = auth_ws(vec![login(&srv.base), chained], vec![]);
    let rec = open_rec(ws.clone()).await;

    rec.send("t", id_of(&ws, "Me")).await.unwrap().unwrap();
    rec.idle().await;

    let list = rec.summaries();
    assert_eq!(srv.count_path("/auth/login"), 1, "the dependency ran");
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].request_id, id_of(&ws, "Me"));
}

#[tokio::test]
async fn errors_before_the_wire_are_not_recorded() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let mut binary = request("Upload", "POST", &format!("{}/up", srv.base));
    binary.body = Body::Binary {
        path: "missing.bin".into(),
        extra: Default::default(),
    };
    let asks = request("Ask", "GET", &format!("{}/{{{{ask}}}}", srv.base));
    let ws = auth_ws(vec![binary, asks], vec![var_prompt("ask", "dflt")]);
    let rec = open_rec(ws.clone()).await;

    assert!(rec.send("t", id_of(&ws, "Upload")).await.is_err());
    let err = rec.send("t", id_of(&ws, "Ask")).await.unwrap_err();
    assert_eq!(err.code(), "template.prompt_required");
    rec.idle().await;

    assert_eq!(srv.count(), 0);
    assert!(rec.summaries().is_empty());
}

#[tokio::test]
async fn strict_send_with_a_missing_variable_is_not_recorded() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(
        vec![request(
            "Strict",
            "GET",
            &format!("{}/{{{{nope}}}}", srv.base),
        )],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let strict = SendContext {
        strict: true,
        ..SendContext::default()
    };

    let err = rec
        .engine()
        .send_for_tab("t", id_of(&ws, "Strict"), strict, CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "template.strict");
    rec.idle().await;

    assert_eq!(srv.count(), 0);
    assert!(rec.summaries().is_empty());
}

#[tokio::test]
async fn oauth2_token_request_is_not_recorded() {
    let _serial = crate::serial_guard();
    let provider = serve(|h| match h.path() {
        "/token" => Reply::json(
            200,
            r#"{"access_token":"at-oauth-1","token_type":"Bearer","expires_in":3600}"#,
        ),
        _ => Reply::new(404, ""),
    });
    let target = serve(|_| Reply::json(200, r#"{"ok":true}"#));
    let mut api = request("Api", "GET", &format!("{}/api", target.base));
    api.auth = Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: format!("{}/token", provider.base),
        auth_url: None,
        device_url: None,
        client_id: "cid".into(),
        client_secret: Some("csec".into()),
        scope: None,
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: true,
        extra_params: None,
        extra: Extra::new(),
    });
    let ws = auth_ws(vec![api], vec![]);
    let rec = open_rec(ws.clone()).await;

    rec.send("t", id_of(&ws, "Api")).await.unwrap().unwrap();
    rec.idle().await;

    assert_eq!(provider.count_path("/token"), 1, "the token was fetched");
    let list = rec.summaries();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].request_id, id_of(&ws, "Api"));
    assert!(!list.iter().any(|s| s.url.contains("/token")), "{list:?}");
}

/// The CLI builds its engine without a data folder: sends work and no database exists.
#[tokio::test]
async fn engine_without_data_dir_records_nothing() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let st = store();
    let env = ws.environments[0].id.to_string();
    put(&st, &store_key(ws.id, &env, "token"), TOKEN);
    let fx = open(&ws, opts(&st)).await;
    assert!(fx.engine.shared().history_error().is_none());
    let mut changes = fx.engine.shared().subscribe_history();

    let view = fx
        .engine
        .send_for_tab(
            "t",
            id_of(&ws, "Me"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.status, 200);
    fx.ok(id_of(&ws, "Me")).await;
    fx.engine.history_idle().await;

    assert!(changes.try_recv().is_err(), "no history change");
    let cwd = std::env::current_dir().unwrap();
    for dir in [fx.root(), cwd.as_path()] {
        assert!(
            history_files(dir).is_empty(),
            "history.sqlite in {}",
            dir.display()
        );
    }
}

#[tokio::test]
async fn recording_emits_history_changed() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let rec = open_rec(ws.clone()).await;
    let mut changes = rec.engine().shared().subscribe_history();

    rec.send("t", id_of(&ws, "Me")).await.unwrap();
    rec.idle().await;

    let changed = changes.try_recv().expect("HistoryChanged after the insert");
    assert_eq!(changed.workspace_id, Some(ws.id));
    assert!(changed.revision > 0);
}

// ---------------------------------------------------------------- store failures

#[tokio::test]
async fn failed_insert_keeps_the_response_and_warns_once_on_the_console_entry() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let st = store();
    let env = ws.environments[0].id.to_string();
    put(&st, &store_key(ws.id, &env, "token"), TOKEN);
    let flaky = Flaky::new(true);
    let engine = engine_opts(opts(&st)).with_history_store(flaky.clone());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(ws.environments[0].id).await;
    let id = id_of(&ws, "Me");
    let mut console_changes = fx.engine.subscribe_console();
    // The write runs in the background and may warn before the send returns: count
    // from before the send (begin, finish, then the warning).
    let before = fx
        .engine
        .console_list(sendrook_model::ConsoleFilter::default())
        .revision;

    let view = fx
        .engine
        .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.status, 200);
    // What the app forwards as the tab's `Completed` response event: the view above,
    // and the response kept for the tab.
    let page = fx
        .engine
        .response_text("t", TextMode::Raw, 0, 10)
        .await
        .unwrap();
    assert_eq!(page.lines, [r#"{"id":42}"#]);
    let finished = console_of(&fx.engine, id);
    fx.engine.history_idle().await;

    let entry = fx.engine.console_get(finished.id).unwrap();
    assert_eq!(write_failed(&entry.warnings), 1, "{:?}", entry.warnings);
    let warning = entry
        .warnings
        .iter()
        .find(|w| w.code == "history.write_failed")
        .unwrap();
    assert!(
        warning.args.get("reason").is_some_and(|r| !r.is_empty()),
        "{warning:?}"
    );
    let mut newest = None;
    loop {
        match console_changes.try_recv() {
            Ok(c) => newest = Some(c.revision),
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(_) => break,
        }
    }
    assert!(
        newest.is_some_and(|r| r >= before + 3),
        "the warning bumps the console revision: {newest:?} after {before}"
    );
    assert_eq!(flaky.count().unwrap(), 0);

    flaky.fail.store(false, Ordering::SeqCst);
    fx.engine
        .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    fx.engine.history_idle().await;

    let next = console_of(&fx.engine, id);
    assert_ne!(next.id, finished.id);
    assert_eq!(write_failed(&next.warnings), 0, "{:?}", next.warnings);
    assert_eq!(flaky.count().unwrap(), 1);
}

#[tokio::test]
async fn unopenable_database_disables_history_without_failing_sends() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(vec![me(&srv.base)], vec![]);
    let data = tempfile::tempdir().unwrap();
    fs::create_dir(data.path().join("history.sqlite")).unwrap();
    let st = store();
    let shared = EngineShared::new(SharedOptions {
        data_dir: Some(data.path().to_path_buf()),
        ..opts(&st)
    })
    .unwrap();
    let err = shared.history_error().expect("history is unavailable");
    assert_eq!(err.code(), "history.unavailable");

    let fx = Fx::open_on(&ws, Engine::with_shared(shared.clone())).await;
    fx.select(ws.environments[0].id).await;
    let id = id_of(&ws, "Me");
    let view = fx
        .engine
        .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.status, 200);
    fx.engine.history_idle().await;
    assert_eq!(write_failed(&console_of(&fx.engine, id).warnings), 0);

    // Injecting through a sibling engine reaches every engine on the same shared state.
    let flaky = Flaky::new(false);
    let _sibling = Engine::with_shared(shared.clone()).with_history_store(flaky.clone());
    assert!(
        shared.history_error().is_none(),
        "an injected store clears the error"
    );
    fx.engine
        .send_for_tab("t", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap();
    fx.engine.history_idle().await;
    assert_eq!(flaky.count().unwrap(), 1);
}

// ---------------------------------------------------------------- masking

#[tokio::test]
async fn leak() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(
        vec![login(&srv.base), me(&srv.base), refresh(&srv.base)],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;

    for name in ["Login", "Me", "Refresh token"] {
        rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
    }
    rec.idle().await;

    let me_hit = srv.hits().into_iter().find(|h| h.path() == "/me").unwrap();
    assert_eq!(
        me_hit.header("authorization").as_deref(),
        Some("Bearer s3cr3t-abc123")
    );
    let login_hit = srv
        .hits()
        .into_iter()
        .find(|h| h.path() == "/auth/login")
        .unwrap();
    assert!(
        login_hit.body_text().contains(PASSWORD),
        "the wire carries the real value"
    );

    let files = history_files(rec.data.path());
    assert!(
        files.iter().any(|p| p.ends_with("history.sqlite")),
        "{files:?}"
    );
    for file in &files {
        let bytes = fs::read(file).unwrap();
        for needle in [TOKEN, PASSWORD, JWT] {
            assert!(!contains(&bytes, needle), "{needle} in {}", file.display());
        }
    }
    assert_eq!(rec.summaries().len(), 3);
}

#[tokio::test]
async fn masked_entries_keep_templates_and_hide_values() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let ws = auth_ws(
        vec![login(&srv.base), me(&srv.base), refresh(&srv.base)],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let mut reasons = Vec::new();
    for name in ["Login", "Me", "Refresh token"] {
        let view = rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
        reasons.push(view.reason);
    }
    rec.idle().await;

    let me_entry = rec.only_of(id_of(&ws, "Me"));
    assert_eq!(
        template_header(&me_entry, "Authorization"),
        "Bearer {{token}}"
    );
    assert_eq!(header(&me_entry, "Authorization"), "***");
    assert!(me_entry.summary.redacted);

    let login_entry = rec.only_of(id_of(&ws, "Login"));
    match &login_entry.request.body {
        Body::Raw { text, .. } => assert!(text.contains("{{password}}"), "{text}"),
        other => panic!("template body: {other:?}"),
    }
    match &login_entry.request_body {
        HistoryBody::Text { text, .. } => {
            assert!(text.contains("ann"), "{text}");
            assert!(!text.contains(PASSWORD), "{text}");
            let json: serde_json::Value = serde_json::from_str(text).unwrap();
            assert_eq!(json["password"], "***", "{text}");
            assert_eq!(json["user"], "ann", "{text}");
        }
        other => panic!("request body: {other:?}"),
    }
    let body = json_body(&rec, login_entry.summary.id);
    assert_eq!(body["access_token"], "***");
    assert_eq!(body["token_type"], "Bearer");
    assert!(login_entry.summary.redacted);

    let refresh_entry = rec.only_of(id_of(&ws, "Refresh token"));
    let sent_url = &refresh_entry.sent.as_ref().unwrap().url;
    assert!(sent_url.contains("token=***"), "{sent_url}");
    assert!(
        refresh_entry.summary.url.contains("token=***"),
        "{}",
        refresh_entry.summary.url
    );
    assert_eq!(refresh_entry.summary.status, Some(401));
    assert_eq!(
        refresh_entry.summary.reason.as_deref(),
        Some(reasons[2].as_str())
    );
    assert!(
        !refresh_entry.summary.url.contains(TOKEN),
        "{}",
        refresh_entry.summary.url
    );

    assert!(
        page(&rec.reader(), ws.id, Some(PASSWORD))
            .entries
            .is_empty()
    );
    assert!(page(&rec.reader(), ws.id, Some(TOKEN)).entries.is_empty());
}

#[tokio::test]
async fn typed_credentials_in_the_template_are_masked() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let mut typed = with_headers(
        request("Typed", "GET", &format!("{}/typed", srv.base)),
        &[("X-Api-Key", "abc123secret"), ("X-Trace", "{{token}}")],
    );
    typed.params = vec![kv("api_key", "{{token}}")];
    typed.auth = bearer("tok-literal-999");
    let ws = auth_ws(vec![typed], vec![]);
    let rec = open_rec(ws.clone()).await;

    rec.send("t", id_of(&ws, "Typed")).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id_of(&ws, "Typed"));
    assert_eq!(template_header(&entry, "X-Api-Key"), "***");
    assert_eq!(template_header(&entry, "X-Trace"), "{{token}}");
    assert_eq!(entry.request.params[0].value, "{{token}}");
    match &entry.request.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "***"),
        other => panic!("auth: {other:?}"),
    }
    assert!(entry.summary.redacted);
    for file in history_files(rec.data.path()) {
        let bytes = fs::read(&file).unwrap();
        for needle in ["abc123secret", "tok-literal-999", TOKEN] {
            assert!(!contains(&bytes, needle), "{needle} in {}", file.display());
        }
    }
}

fn masked_fields(warnings: &[Diagnostic]) -> Vec<String> {
    warnings
        .iter()
        .filter(|d| d.code == "history.masked_fields")
        .flat_map(|d| {
            d.args
                .get("fields")
                .map(|f| f.split(", ").map(str::to_owned).collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .collect()
}

/// No history file holds any of `needles`.
fn assert_not_stored(rec: &Rec, needles: &[&str]) {
    let files = history_files(rec.data.path());
    assert!(
        files.iter().any(|p| p.ends_with("history.sqlite")),
        "{files:?}"
    );
    for file in &files {
        let bytes = fs::read(file).unwrap();
        for needle in needles {
            assert!(!contains(&bytes, needle), "{needle} in {}", file.display());
        }
    }
}

#[tokio::test]
async fn a_password_typed_into_the_url_is_masked_in_the_template() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let typed = srv.base.replacen("http://", "http://ann:p4ss-url-77@", 1);
    let templated = srv.base.replacen("http://", "http://ann:{{password}}@", 1);
    let ws = auth_ws(
        vec![
            request("UrlTyped", "GET", &format!("{typed}/u")),
            request("UrlVar", "GET", &format!("{templated}/u")),
        ],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    for name in ["UrlTyped", "UrlVar"] {
        rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
    }
    rec.idle().await;

    let entry = rec.only_of(id_of(&ws, "UrlTyped"));
    assert!(
        entry.request.url.starts_with("http://ann:***@"),
        "{}",
        entry.request.url
    );
    assert!(entry.request.url.ends_with("/u"), "{}", entry.request.url);
    assert!(entry.summary.redacted);
    let entry = rec.only_of(id_of(&ws, "UrlVar"));
    assert!(
        entry.request.url.starts_with("http://ann:{{password}}@"),
        "{}",
        entry.request.url
    );
    assert_not_stored(&rec, &["p4ss-url-77", PASSWORD]);
}

const PEM: &str = include_str!("../../auth/tests/fixtures/jwt/rsa_rfc7515_a2.pem");
const PEM_LINE: &str = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCh+BYK4uPJtGXO";

fn jwt(algorithm: JwtAlgorithm, secret: Option<&str>, private_key: Option<&str>) -> Auth {
    Auth::Jwt(JwtAuth {
        algorithm,
        secret: secret.map(str::to_owned),
        secret_base64: false,
        private_key: private_key.map(str::to_owned),
        key_path: None,
        header_json: None,
        payload_json: r#"{"sub":"ann"}"#.into(),
        add_to: AuthPlacement::Header,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    })
}

/// One request per auth kind, each with literal values in every secret field but one
/// `{{password}}` reference.
fn typed_auth(base: &str, token_url: &str) -> Vec<Request> {
    let at = |name: &str, auth: Auth| {
        let mut r = request(name, "GET", &format!("{base}/a"));
        r.auth = auth;
        r
    };
    vec![
        at(
            "JwtHs",
            jwt(JwtAlgorithm::Hs256, Some("jwt-hmac-lit-1"), None),
        ),
        at("JwtRs", jwt(JwtAlgorithm::Rs256, None, Some(PEM))),
        at(
            "OAuth1",
            Auth::Oauth1(OAuth1Auth {
                signature_method: OAuth1Method::HmacSha1,
                consumer_key: "ck".into(),
                consumer_secret: Some("oa1-csec-lit".into()),
                token: Some("oa1-tok-lit".into()),
                token_secret: Some("oa1-tsec-lit".into()),
                callback: None,
                verifier: None,
                realm: None,
                add_to: OAuth1Placement::Header,
                include_body_hash: false,
                extra: Extra::new(),
            }),
        ),
        at(
            "Aws",
            Auth::AwsSigv4(AwsSigV4Auth {
                access_key: "AKIDEXAMPLE".into(),
                secret_key: "{{password}}".into(),
                session_token: Some("aws-sess-lit".into()),
                region: "us-east-1".into(),
                service: "execute-api".into(),
                add_to: AuthPlacement::Header,
                extra: Extra::new(),
            }),
        ),
        at(
            "OAuth2Pw",
            Auth::Oauth2(OAuth2Auth {
                grant: OAuth2Grant::Password,
                token_url: token_url.to_owned(),
                auth_url: None,
                device_url: None,
                client_id: "cid".into(),
                client_secret: None,
                scope: None,
                audience: None,
                resource: None,
                username: Some("ann".into()),
                password: Some("oa2-pass-lit".into()),
                pkce: false,
                callback_url: None,
                client_auth: OAuth2ClientAuth::Body,
                token_prefix: None,
                add_to: AuthPlacement::Header,
                auto_refresh: false,
                extra_params: None,
                extra: Extra::new(),
            }),
        ),
    ]
}

#[tokio::test]
async fn typed_jwt_oauth1_aws_and_oauth2_password_fields_are_masked() {
    let _serial = crate::serial_guard();
    let provider = serve(|h| match h.path() {
        "/token" => Reply::json(
            200,
            r#"{"access_token":"at-oauth-pw","token_type":"Bearer","expires_in":3600}"#,
        ),
        _ => Reply::new(404, ""),
    });
    let srv = auth_server();
    let ws = auth_ws(
        typed_auth(&srv.base, &format!("{}/token", provider.base)),
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let names = ["JwtHs", "JwtRs", "OAuth1", "Aws", "OAuth2Pw"];
    for name in names {
        rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
    }
    rec.idle().await;

    let opened = |name: &str| {
        let entry = rec.only_of(id_of(&ws, name));
        assert!(entry.summary.redacted, "{name}");
        entry
    };
    match opened("JwtHs").request.auth {
        Auth::Jwt(a) => assert_eq!(a.secret.as_deref(), Some("***")),
        other => panic!("jwt hs: {other:?}"),
    }
    match opened("JwtRs").request.auth {
        Auth::Jwt(a) => assert_eq!(a.private_key.as_deref(), Some("***")),
        other => panic!("jwt rs: {other:?}"),
    }
    match opened("OAuth1").request.auth {
        Auth::Oauth1(a) => {
            assert_eq!(a.consumer_secret.as_deref(), Some("***"));
            assert_eq!(a.token.as_deref(), Some("***"));
            assert_eq!(a.token_secret.as_deref(), Some("***"));
            assert_eq!(a.consumer_key, "ck");
        }
        other => panic!("oauth1: {other:?}"),
    }
    match opened("Aws").request.auth {
        Auth::AwsSigv4(a) => {
            assert_eq!(a.session_token.as_deref(), Some("***"));
            assert_eq!(a.secret_key, "{{password}}");
        }
        other => panic!("aws: {other:?}"),
    }
    match opened("OAuth2Pw").request.auth {
        Auth::Oauth2(a) => {
            assert_eq!(a.password.as_deref(), Some("***"));
            assert_eq!(a.username.as_deref(), Some("ann"));
        }
        other => panic!("oauth2: {other:?}"),
    }

    let expected: [(&str, &[&str]); 5] = [
        ("JwtHs", &["auth.secret"]),
        ("JwtRs", &["auth.private_key"]),
        (
            "OAuth1",
            &["auth.consumer_secret", "auth.token", "auth.token_secret"],
        ),
        ("Aws", &["auth.session_token"]),
        ("OAuth2Pw", &["auth.password"]),
    ];
    for (name, keys) in expected {
        let entry = rec.only_of(id_of(&ws, name)).summary.id;
        let opened = rec
            .engine()
            .history_open(&Id::new().to_string(), entry)
            .await
            .unwrap();
        let fields = masked_fields(&opened.warnings);
        for key in keys {
            assert!(fields.iter().any(|f| f == key), "{name}: {fields:?}");
        }
        assert!(
            !fields.iter().any(|f| f == "auth.secret_key"),
            "{name}: {fields:?}"
        );
    }

    assert_not_stored(
        &rec,
        &[
            "jwt-hmac-lit-1",
            PEM_LINE,
            "oa1-csec-lit",
            "oa1-tok-lit",
            "oa1-tsec-lit",
            "aws-sess-lit",
            "oa2-pass-lit",
            PASSWORD,
        ],
    );
}

#[tokio::test]
async fn request_without_secrets_is_stored_verbatim() {
    let _serial = crate::serial_guard();
    let srv = serve(|_| Reply::json(200, r#"{"name":"plain","n":1}"#));
    let ws = auth_ws(
        vec![request("Plain", "GET", &format!("{}/plain", srv.base))],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;

    rec.send("t", id_of(&ws, "Plain")).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id_of(&ws, "Plain"));
    assert!(!entry.summary.redacted);
    assert_eq!(
        body_of(&rec, entry.summary.id).bytes,
        br#"{"name":"plain","n":1}"#
    );
}

// ---------------------------------------------------------------- bodies

async fn body_rec(len: usize) -> (Rec, Id, Server) {
    let srv = serve(move |_| Reply::new(200, vec![b'a'; len]));
    let ws = auth_ws(
        vec![request("Big", "GET", &format!("{}/big", srv.base))],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let id = id_of(&ws, "Big");
    (rec, id, srv)
}

#[tokio::test]
async fn response_body_over_the_limit_is_cut() {
    let _serial = crate::serial_guard();
    let (rec, id, _srv) = body_rec(MIB + 1).await;
    rec.send("t", id).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id);
    assert!(entry.summary.truncated);
    assert_eq!(entry.summary.body_len, (MIB + 1) as u64);
    let body = body_of(&rec, entry.summary.id);
    assert_eq!(body.bytes.len(), MIB);
    assert!(body.truncated);
}

#[tokio::test]
async fn response_body_at_the_limit_is_whole() {
    let _serial = crate::serial_guard();
    let (rec, id, _srv) = body_rec(MIB).await;
    rec.send("t", id).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id);
    assert!(!entry.summary.truncated);
    assert_eq!(entry.summary.body_len, MIB as u64);
    assert_eq!(body_of(&rec, entry.summary.id).bytes.len(), MIB);
}

#[tokio::test]
async fn empty_response_body() {
    let _serial = crate::serial_guard();
    let (rec, id, _srv) = body_rec(0).await;
    rec.send("t", id).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id);
    assert_eq!(entry.summary.body_len, 0);
    assert!(!entry.summary.truncated);
}

#[tokio::test]
async fn configured_body_limit_applies() {
    let _serial = crate::serial_guard();
    let (rec, id, _srv) = body_rec(5_000).await;
    let snap = rec.engine().user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_body_bytes = 2_048;
    rec.engine()
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();

    rec.send("t", id).await.unwrap().unwrap();
    rec.idle().await;

    let entry = rec.only_of(id);
    assert!(entry.summary.truncated);
    assert_eq!(entry.summary.body_len, 5_000);
    assert_eq!(body_of(&rec, entry.summary.id).bytes.len(), 2_048);
}

#[tokio::test]
async fn raw_request_body_over_the_limit_is_cut() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let mut raw = request("RawBig", "POST", &format!("{}/raw", srv.base));
    raw.body = Body::raw(RawLang::Text, "r".repeat(5_000));
    let mut small = request("RawSmall", "POST", &format!("{}/raw", srv.base));
    small.body = Body::raw(RawLang::Text, "s".repeat(2_048));
    let ws = auth_ws(vec![raw, small], vec![]);
    let rec = open_rec(ws.clone()).await;
    let snap = rec.engine().user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_body_bytes = 2_048;
    rec.engine()
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();

    for name in ["RawBig", "RawSmall"] {
        rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
    }
    rec.idle().await;

    match rec.only_of(id_of(&ws, "RawBig")).request_body {
        HistoryBody::Text { text, truncated } => {
            assert_eq!(text, "r".repeat(2_048));
            assert!(truncated);
        }
        other => panic!("raw: {other:?}"),
    }
    match rec.only_of(id_of(&ws, "RawSmall")).request_body {
        HistoryBody::Text { text, truncated } => {
            assert_eq!(text, "s".repeat(2_048));
            assert!(!truncated);
        }
        other => panic!("raw: {other:?}"),
    }
}

#[tokio::test]
async fn form_values_over_the_limit_are_cut_and_their_tail_is_not_searchable() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let mut form = request("FormBig", "POST", &format!("{}/form", srv.base));
    let big = format!("zqxformhead {}zqxformtail", "f ".repeat(1_024));
    form.body = Body::form_urlencoded(vec![kv("user", "ann"), kv("note", &big)]);
    let ws = auth_ws(vec![form], vec![]);
    let rec = open_rec(ws.clone()).await;
    let snap = rec.engine().user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_body_bytes = 2_048;
    rec.engine()
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();

    rec.send("t", id_of(&ws, "FormBig")).await.unwrap().unwrap();
    rec.idle().await;
    let hit = srv
        .hits()
        .into_iter()
        .find(|h| h.path() == "/form")
        .unwrap();
    assert!(hit.body_text().contains("zqxformtail"), "the wire is whole");

    match rec.only_of(id_of(&ws, "FormBig")).request_body {
        HistoryBody::Form { fields } => {
            assert!(
                fields.contains(&("user".into(), "ann".into())),
                "{fields:?}"
            );
            let total: usize = fields.iter().map(|(_, v)| v.len()).sum();
            assert!(total <= 2_048, "{total} bytes");
            let note = &fields.iter().find(|(k, _)| k == "note").unwrap().1;
            assert!(big.starts_with(note.as_str()), "a prefix of the value");
            assert!(!note.contains("zqxformtail"));
        }
        other => panic!("form: {other:?}"),
    }
    let found = page(&rec.reader(), ws.id, Some("zqxformhead")).entries;
    assert_eq!(found.len(), 1, "the kept prefix is searchable");
    assert_eq!(found[0].request_id, id_of(&ws, "FormBig"));
    assert!(
        page(&rec.reader(), ws.id, Some("zqxformtail"))
            .entries
            .is_empty()
    );
}

#[tokio::test]
async fn spilled_body_stays_readable_in_the_tab() {
    let _serial = crate::serial_guard();
    let tmp = crate::private_temp_dir();
    let line = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n";
    let lines = 12 * MIB / line.len();
    let text = line.repeat(lines);
    let total = text.len();
    let srv = serve(move |_| Reply::new(200, text.clone()));
    let ws = auth_ws(
        vec![request("Huge", "GET", &format!("{}/huge", srv.base))],
        vec![],
    );
    let rec = open_rec(ws.clone()).await;
    let id = id_of(&ws, "Huge");

    let view = rec.send("tab-huge", id).await.unwrap().unwrap();
    assert_eq!(view.body.len, total as u64);
    rec.idle().await;
    let spilled = |len: usize| {
        fs::read_dir(tmp)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("sendrook-")
            })
            .filter(|p| fs::metadata(p).is_ok_and(|m| m.len() == len as u64))
            .count()
    };
    assert_eq!(
        spilled(total),
        1,
        "the spill file survives the history write"
    );

    let entry = rec.only_of(id);
    assert!(entry.summary.truncated);
    assert_eq!(entry.summary.body_len, total as u64);
    assert_eq!(body_of(&rec, entry.summary.id).bytes.len(), MIB);

    let tail = rec
        .engine()
        .response_text("tab-huge", TextMode::Raw, lines as u64 - 1, 1)
        .await
        .unwrap();
    assert_eq!(
        tail.lines.len(),
        1,
        "the last line is read from the spill file"
    );
    assert_eq!(tail.lines[0], line.trim_end());
}

#[tokio::test]
async fn request_bodies_are_summarised_by_kind() {
    let _serial = crate::serial_guard();
    let srv = auth_server();
    let base = &srv.base;
    let mut raw = request("Raw", "POST", &format!("{base}/raw"));
    raw.body = Body::raw(RawLang::Text, "hello raw");
    let mut form = request("Form", "POST", &format!("{base}/form"));
    form.body = Body::form_urlencoded(vec![kv("user", "ann"), kv("password", "{{password}}")]);
    let mut multi = request("Multi", "POST", &format!("{base}/multi"));
    multi.body = Body::Multipart {
        parts: vec![
            MultipartPart::new(
                "note",
                PartValue::Text {
                    value: "hello part".into(),
                    extra: Default::default(),
                },
            ),
            MultipartPart::new(
                "upload",
                PartValue::File {
                    path: "data.bin".into(),
                    content_type: None,
                    extra: Default::default(),
                },
            ),
        ],
        extra: Default::default(),
    };
    let mut binary = request("Bin", "POST", &format!("{base}/bin"));
    binary.body = Body::Binary {
        path: "data.bin".into(),
        extra: Default::default(),
    };
    let ws = auth_ws(vec![raw, form, multi, binary], vec![]);
    let rec = open_rec(ws.clone()).await;
    let payload = b"BINARY-PAYLOAD-7f3e9";
    fs::write(rec.fx.path("data.bin"), payload).unwrap();

    for name in ["Raw", "Form", "Multi", "Bin"] {
        rec.send("t", id_of(&ws, name)).await.unwrap().unwrap();
    }
    rec.idle().await;

    match rec.only_of(id_of(&ws, "Raw")).request_body {
        HistoryBody::Text { text, truncated } => {
            assert_eq!(text, "hello raw");
            assert!(!truncated);
        }
        other => panic!("raw: {other:?}"),
    }
    match rec.only_of(id_of(&ws, "Form")).request_body {
        HistoryBody::Form { fields } => {
            assert!(
                fields.contains(&("user".into(), "ann".into())),
                "{fields:?}"
            );
            assert!(
                fields.contains(&("password".into(), "***".into())),
                "{fields:?}"
            );
        }
        other => panic!("form: {other:?}"),
    }
    match rec.only_of(id_of(&ws, "Multi")).request_body {
        HistoryBody::Multipart { parts } => {
            let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, ["note", "upload"]);
            let file = parts[1].file.as_deref().unwrap();
            assert!(file.ends_with("data.bin"), "{file}");
            assert!(
                parts[1]
                    .text
                    .as_deref()
                    .is_none_or(|t| !t.contains("BINARY-PAYLOAD-7f3e9")),
                "{parts:?}"
            );
        }
        other => panic!("multipart: {other:?}"),
    }
    match rec.only_of(id_of(&ws, "Bin")).request_body {
        HistoryBody::File { path, size } => {
            assert!(path.ends_with("data.bin"), "{path}");
            assert_eq!(size, payload.len() as u64);
        }
        other => panic!("binary: {other:?}"),
    }
    for file in history_files(rec.data.path()) {
        let bytes = fs::read(&file).unwrap();
        assert!(
            !contains(&bytes, "BINARY-PAYLOAD-7f3e9"),
            "file bytes in {}",
            file.display()
        );
    }
}
