//! The engine's history API: listing within the engine's workspace, viewing and
//! opening stored entries, unsaved drafts made from an entry (edit, send through the
//! parent, save as, discard), masked-field warnings, header diffs of stored responses
//! and the disabled-history error on every call.
//!
//! Everything talks to 127.0.0.1 only; data dirs and workspaces are temp dirs.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use common::*;
use sendrook_engine::{CancellationToken, Engine, EngineError, HistoryStore, SharedOptions};
use sendrook_model::{
    Body, Diagnostic, DiffKind, DiffPart, DiffRow, HistoryBody, HistoryChanged, HistoryClearScope,
    HistoryCursor, HistoryOutcome, HistoryQuery, HistorySettings, HistorySummary, Id, Item,
    NodeKind, RawLang, Request, RequestEdit, ResponseRef, ResponseSource, ResponseView,
    SendContext, TextMode, TransformView, TreeNode, Workspace,
};
use sendrook_storage::{History, NewEntry};
use tempfile::TempDir;

const TOKEN: &str = "s3cr3t-abc123";
const PASSWORD: &str = "hunter2-pass";
const KIB: usize = 1024;

// ---------------------------------------------------------------- fixture

/// `/auth/login` → token JSON, `/auth/refresh_token` → 401, `/me` → `{"id":42}` with
/// `X-Request-Id: 1`, `/echo` → `hello me`, `/far` / `/near` → 70 KiB with a marker
/// at 66 KiB / 100 B, anything else → `ok`.
fn fixture_route(hit: &Hit) -> Reply {
    match hit.path() {
        "/auth/login" => Reply::json(
            200,
            r#"{"access_token":"eyJhbGciOi.payload.sig","token_type":"Bearer","expires_in":900}"#,
        ),
        "/auth/refresh_token" => Reply::json(401, r#"{"error":"expired"}"#),
        "/me" => Reply::json(200, r#"{"id":42}"#).header("X-Request-Id", "1"),
        "/echo" => Reply::new(200, "hello me").header("Content-Type", "text/plain"),
        "/far" => Reply::new(200, padded("zzfarmarker", 66 * KIB)),
        "/near" => Reply::new(200, padded("zznearmarker", 100)),
        _ => Reply::new(200, "ok").header("Content-Type", "text/plain"),
    }
}

/// 70 KiB of filler with `marker` at byte `at`.
fn padded(marker: &str, at: usize) -> Vec<u8> {
    let mut body = vec![b'.'; 70 * KIB];
    body[at..at + marker.len()].copy_from_slice(marker.as_bytes());
    body
}

fn fixture() -> Server {
    serve(fixture_route)
}

#[derive(Clone, Copy)]
struct Ids {
    workspace: Id,
    auth: Id,
    login: Id,
    me: Id,
    refresh: Id,
    dev: Id,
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
    let (login_id, me_id, refresh_id) = (login.id, me.id, refresh.id);
    let mut items = vec![
        Item::Request(login),
        Item::Request(me),
        Item::Request(refresh),
    ];
    items.extend(extra.into_iter().map(Item::Request));
    let auth = collection("Auth", items);
    let auth_id = auth.id;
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
        auth: auth_id,
        login: login_id,
        me: me_id,
        refresh: refresh_id,
        dev: dev_id,
    };
    (ws, ids)
}

/// An open `cv-api` whose engine keeps its data in `data`, `Development` selected and
/// both secrets in the store.
struct Hx {
    dir: TempDir,
    engine: Engine,
    ids: Ids,
    _data: TempDir,
}

impl Hx {
    async fn open(base: &str) -> Hx {
        Hx::open_extra(base, vec![]).await
    }

    async fn open_extra(base: &str, extra: Vec<Request>) -> Hx {
        let (ws, ids) = cv_api(base, extra);
        Hx::build(ws, ids, tempfile::tempdir().unwrap()).await
    }

    async fn build(ws: Workspace, ids: Ids, data: TempDir) -> Hx {
        Hx::build_with(ws, ids, data, None).await
    }

    /// `cv-api` with `history` injected through `Engine::with_history_store`.
    async fn open_store(base: &str, history: Arc<dyn HistoryStore>) -> Hx {
        let (ws, ids) = cv_api(base, vec![]);
        Hx::build_with(ws, ids, tempfile::tempdir().unwrap(), Some(history)).await
    }

    async fn build_with(
        ws: Workspace,
        ids: Ids,
        data: TempDir,
        history: Option<Arc<dyn HistoryStore>>,
    ) -> Hx {
        let st = store();
        let env = ids.dev.to_string();
        put(&st, &store_key(ws.id, &env, "token"), TOKEN);
        put(&st, &store_key(ws.id, &env, "password"), PASSWORD);
        let options = SharedOptions {
            data_dir: Some(data.path().to_path_buf()),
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
            dir,
            engine,
            ids,
            _data: data,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    async fn send_tab(&self, tab: &str, id: Id) -> Result<Option<ResponseView>, EngineError> {
        self.engine
            .send_for_tab(tab, id, SendContext::default(), CancellationToken::new())
            .await
    }

    /// Sends `id` from a fresh tab, expects a completed exchange; returns (tab, view).
    async fn send(&self, id: Id) -> (String, ResponseView) {
        let tab = Id::new().to_string();
        let view = self
            .send_tab(&tab, id)
            .await
            .unwrap_or_else(|e| panic!("send: {}", e.code()))
            .expect("unexpected cancel");
        (tab, view)
    }

    async fn idle(&self) {
        self.engine.history_idle().await;
    }

    /// Every entry of the engine's workspace, newest first (after the pending writes).
    async fn all(&self) -> Vec<HistorySummary> {
        self.idle().await;
        list_all(&self.engine).await
    }

    /// The newest entry of `request`.
    async fn entry_of(&self, request: Id) -> HistorySummary {
        self.all()
            .await
            .into_iter()
            .find(|e| e.request_id == request)
            .unwrap_or_else(|| panic!("no history entry for {request}"))
    }
}

fn query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    }
}

/// Every page of `history_list` without text, newest first.
async fn list_all(engine: &Engine) -> Vec<HistorySummary> {
    search(engine, None).await
}

/// Every page of `history_list` with `text`, newest first.
async fn search(engine: &Engine, text: Option<&str>) -> Vec<HistorySummary> {
    let mut out = vec![];
    let mut before: Option<HistoryCursor> = None;
    loop {
        let page = engine
            .history_list(HistoryQuery {
                text: text.map(str::to_string),
                before: before.take(),
                ..query()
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

/// Body text held under viewer `view` (raw lines joined with `\n`).
async fn view_text(engine: &Engine, view: &str) -> String {
    engine
        .response_text(view, TextMode::Raw, 0, 100_000)
        .await
        .unwrap()
        .lines
        .join("\n")
}

/// `(id, name)` of the requests directly under the collection or folder `parent`.
async fn requests_under(fx: &Hx, parent: Id) -> Vec<(Id, String)> {
    fn find(nodes: &[TreeNode], parent: Id) -> Option<&TreeNode> {
        nodes.iter().find_map(|n| {
            if n.id == parent {
                Some(n)
            } else {
                find(&n.children, parent)
            }
        })
    }
    let tree = fx.engine.tree().await.unwrap();
    let node = find(&tree.nodes, parent).expect("parent in the tree");
    node.children
        .iter()
        .filter(|c| c.kind == NodeKind::Request)
        .map(|c| (c.id, c.name.clone()))
        .collect()
}

/// Sends `request` once and opens its newest entry as an unsaved draft; returns the
/// draft id and the entry id.
async fn open_draft(fx: &Hx, request: Id) -> (Id, Id) {
    fx.send(request).await;
    let entry = fx.entry_of(request).await.id;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry)
        .await
        .unwrap();
    (opened.draft.request.id, entry)
}

// ---------------------------------------------------------------- disabled

#[tokio::test]
async fn every_history_call_reports_the_disabled_store() {
    let srv = fixture();
    let data = tempfile::tempdir().unwrap();
    fs::create_dir(data.path().join("history.sqlite")).unwrap();
    let (ws, ids) = cv_api(&srv.base, vec![]);
    let fx = Hx::build(ws, ids, data).await;
    let code = fx
        .engine
        .shared()
        .history_error()
        .expect("history is off")
        .code()
        .to_string();
    let id = Id::new();
    let view = Id::new().to_string();

    assert_eq!(err_code(fx.engine.history_list(query()).await), code);
    assert_eq!(err_code(fx.engine.history_get(id).await), code);
    assert_eq!(err_code(fx.engine.history_view(&view, id).await), code);
    assert_eq!(err_code(fx.engine.history_open(&view, id).await), code);
    assert_eq!(
        err_code(fx.engine.history_save(id, fx.ids.auth, None).await),
        code
    );
    assert_eq!(
        err_code(fx.engine.request_save_as(id, fx.ids.auth, None).await),
        code
    );
    assert_eq!(err_code(fx.engine.history_delete(vec![id]).await), code);
    assert_eq!(
        err_code(fx.engine.history_clear(HistoryClearScope::All).await),
        code
    );
    let (_, sent) = fx.send(fx.ids.me).await;
    assert_eq!(
        err_code(
            fx.engine
                .response_diff(
                    Id::new(),
                    ResponseRef::Snapshot {
                        id: sent.snapshot_id
                    },
                    ResponseRef::History { id },
                    DiffPart::Body,
                )
                .await
        ),
        code
    );
    fx.idle().await;
    assert_no_history_warning(&fx, fx.ids.me);
}

/// `request` has a console entry and no console entry carries a `history.*` warning.
fn assert_no_history_warning(fx: &Hx, request: Id) {
    console_of(&fx.engine, request);
    for e in console(&fx.engine) {
        let history: Vec<&str> = e
            .warnings
            .iter()
            .map(|d| d.code.as_str())
            .filter(|c| c.starts_with("history."))
            .collect();
        assert!(history.is_empty(), "{history:?}");
    }
}

#[tokio::test]
async fn too_new_database_turns_history_off_and_stays_untouched() {
    let srv = fixture();
    let data = tempfile::tempdir().unwrap();
    let db = data.path().join("history.sqlite");
    {
        let h = History::open(&db).unwrap();
        let now = now_ms();
        h.insert(entry(Id::new(), 0, now), &HistorySettings::default(), now)
            .unwrap();
    }
    let mut bytes = fs::read(&db).unwrap();
    bytes[60..64].copy_from_slice(&99u32.to_be_bytes());
    fs::write(&db, &bytes).unwrap();
    let (ws, ids) = cv_api(&srv.base, vec![]);
    let fx = Hx::build(ws, ids, data).await;

    assert_eq!(
        fx.engine
            .shared()
            .history_error()
            .expect("history is off")
            .code(),
        "history.too_new"
    );
    assert_eq!(
        err_code(fx.engine.history_list(query()).await),
        "history.too_new"
    );
    let (_, view) = fx.send(fx.ids.me).await;
    assert_eq!(view.status, 200);
    fx.idle().await;
    assert_no_history_warning(&fx, fx.ids.me);
    assert_eq!(fs::read(&db).unwrap(), bytes, "database changed");
}

// ---------------------------------------------------------------- list / clear

/// Opens workspace `billing` (`Invoices`: `GET <base>/billing/token-invoices`) on the
/// shared state of `fx` and sends `Invoices` `times` times; returns its engine and dir.
async fn billing(fx: &Hx, base: &str, times: usize) -> (Engine, Id, TempDir) {
    let invoices = request("Invoices", "GET", &format!("{base}/billing/token-invoices"));
    let id = invoices.id;
    let ws = workspace(vec![collection("Billing", vec![Item::Request(invoices)])]);
    let engine = Engine::with_shared(fx.engine.shared().clone());
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    engine.open_workspace(dir.path()).await.unwrap();
    for _ in 0..times {
        engine
            .send_for_tab(
                &Id::new().to_string(),
                id,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap();
    }
    engine.history_idle().await;
    (engine, id, dir)
}

#[tokio::test]
async fn list_and_clear_stay_in_the_engine_workspace() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh] {
        fx.send(id).await;
    }
    let (billing, invoices, _dir) = billing(&fx, &srv.base, 2).await;

    let listed = fx.all().await;
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert!(listed.iter().all(|e| e.workspace_id == fx.ids.workspace));

    let cleared = fx
        .engine
        .history_clear(HistoryClearScope::Workspace)
        .await
        .unwrap();
    assert_eq!(cleared, 3);
    assert!(list_all(&fx.engine).await.is_empty());
    let left = list_all(&billing).await;
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|e| e.request_id == invoices));

    fx.engine
        .history_clear(HistoryClearScope::All)
        .await
        .unwrap();
    assert!(list_all(&billing).await.is_empty());
}

// ---------------------------------------------------------------- view

#[tokio::test]
async fn view_replaces_the_viewer_content_and_close_releases_it() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.login).await;
    fx.send(fx.ids.me).await;
    let login = fx.entry_of(fx.ids.login).await.id;
    let me = fx.entry_of(fx.ids.me).await.id;
    let view_id = Id::new().to_string();

    fx.engine.history_view(&view_id, login).await.unwrap();
    assert!(
        view_text(&fx.engine, &view_id)
            .await
            .contains("access_token")
    );

    let view = fx
        .engine
        .history_view(&view_id, me)
        .await
        .unwrap()
        .expect("stored response");
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: me,
            truncated: false
        }
    );
    let text = view_text(&fx.engine, &view_id).await;
    assert!(text.contains("42"), "{text}");
    assert!(!text.contains("access_token"), "{text}");

    fx.engine.close_response(&view_id);
    assert!(
        fx.engine
            .response_text(&view_id, TextMode::Raw, 0, 10)
            .await
            .is_err()
    );
}

// ---------------------------------------------------------------- unsaved drafts

#[tokio::test]
async fn edited_draft_is_dirty_and_discard_drops_it() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let (draft, _) = open_draft(&fx, fx.ids.me).await;

    let edited = fx
        .engine
        .edit_request(draft, RequestEdit::Name("Me v2".into()))
        .await
        .unwrap();
    assert_eq!(edited.request.name, "Me v2");
    assert_eq!(
        fx.engine.request(draft).await.unwrap().request.name,
        "Me v2"
    );
    assert!(fx.engine.dirty_requests().await.contains(&draft));

    let _ = fx.engine.discard_draft(draft).await;
    assert!(!fx.engine.dirty_requests().await.contains(&draft));
    let missing = err_code(fx.engine.request(Id::new()).await);
    assert_eq!(err_code(fx.engine.request(draft).await), missing);
}

#[tokio::test]
async fn save_as_writes_the_edited_draft_under_the_parent() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let (draft, _) = open_draft(&fx, fx.ids.me).await;
    fx.engine
        .edit_request(draft, RequestEdit::Name("Me v2".into()))
        .await
        .unwrap();

    let saved = fx
        .engine
        .request_save_as(draft, fx.ids.auth, None)
        .await
        .unwrap();
    assert_eq!(saved.request_id, draft);
    let now = fx.engine.request(draft).await.unwrap();
    assert_eq!(now.request.name, "Me v2");
    assert!(!now.dirty);
    assert!(!fx.engine.dirty_requests().await.contains(&draft));
    assert!(fx.engine.item_file(draft).unwrap().is_file());
    assert!(
        requests_under(&fx, fx.ids.auth)
            .await
            .contains(&(draft, "Me v2".to_string()))
    );
    let file = fx.engine.item_file(draft).unwrap();
    let yaml = std::fs::read_to_string(&file).unwrap();
    assert!(yaml.contains("Bearer {{token}}"), "{yaml}");
}

#[tokio::test]
async fn save_as_with_a_name_uses_that_name() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let (draft, _) = open_draft(&fx, fx.ids.me).await;
    fx.engine
        .request_save_as(draft, fx.ids.auth, Some("Me final".into()))
        .await
        .unwrap();
    assert_eq!(
        fx.engine.request(draft).await.unwrap().request.name,
        "Me final"
    );
}

#[tokio::test]
async fn save_as_under_an_unknown_parent_writes_nothing() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let (draft, _) = open_draft(&fx, fx.ids.me).await;
    let before = files(fx.root());
    assert_eq!(
        err_code(fx.engine.request_save_as(draft, Id::new(), None).await),
        "history.parent_missing"
    );
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn save_as_without_a_name_or_edits_keeps_the_draft_name() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let (draft, _) = open_draft(&fx, fx.ids.me).await;
    let saved = fx
        .engine
        .request_save_as(draft, fx.ids.auth, None)
        .await
        .unwrap();
    assert_eq!(saved.request_id, draft);
    let now = fx.engine.request(draft).await.unwrap();
    assert_eq!(now.request.name, "Me");
    assert!(!now.dirty);
    assert!(!fx.engine.dirty_requests().await.contains(&draft));
    assert!(
        requests_under(&fx, fx.ids.auth)
            .await
            .contains(&(draft, "Me".to_string()))
    );
}

#[tokio::test]
async fn history_save_without_a_name_keeps_the_request_name() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, None)
        .await
        .unwrap();
    assert_ne!(saved.request_id, fx.ids.me);
    assert_eq!(
        fx.engine
            .request(saved.request_id)
            .await
            .unwrap()
            .request
            .name,
        "Me"
    );
}

/// `cv-api` whose `Auth` collection holds variable `who`, header `X-Folder: {{who}}`
/// and bearer auth `{{token}}`, plus request `Whoami` (inherits auth, no headers).
fn inheriting(base: &str) -> (Workspace, Ids, Id) {
    let whoami = request("Whoami", "GET", "{{baseUrl}}/me");
    let id = whoami.id;
    let (mut ws, ids) = cv_api(base, vec![whoami]);
    let auth = &mut ws.collections[0];
    auth.variables = vec![var("who", "auth-folder")];
    auth.headers = vec![kv("X-Folder", "{{who}}")];
    auth.auth = bearer("{{token}}");
    (ws, ids, id)
}

#[tokio::test]
async fn draft_sends_with_the_variables_headers_and_auth_of_its_parent() {
    let srv = fixture();
    let (ws, ids, whoami) = inheriting(&srv.base);
    let fx = Hx::build(ws, ids, tempfile::tempdir().unwrap()).await;
    let (draft, _) = open_draft(&fx, whoami).await;

    let (_, view) = fx.send(draft).await;
    assert_eq!(view.status, 200);
    let hit = srv.hits().into_iter().last().unwrap();
    assert_eq!(hit.path(), "/me");
    assert_eq!(hit.header("x-folder").as_deref(), Some("auth-folder"));
    assert_eq!(
        hit.header("authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let recorded: Vec<_> = fx
        .all()
        .await
        .into_iter()
        .filter(|e| e.request_id == draft)
        .collect();
    assert_eq!(recorded.len(), 1);
}

#[tokio::test]
async fn draft_without_parent_resolves_from_the_workspace_root() {
    let srv = fixture();
    let (ws, ids, whoami) = inheriting(&srv.base);
    let fx = Hx::build(ws, ids, tempfile::tempdir().unwrap()).await;
    fx.send(whoami).await;
    let entry = fx.entry_of(whoami).await.id;
    fx.engine.delete_items(&[fx.ids.auth]).await.unwrap();
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry)
        .await
        .unwrap();
    assert_eq!(opened.parent_id, None);

    let (_, view) = fx.send(opened.draft.request.id).await;
    assert_eq!(view.status, 200);
    let hit = srv.hits().into_iter().last().unwrap();
    assert_eq!(hit.path(), "/me", "environment variables still resolve");
    assert_eq!(hit.header("x-folder"), None);
    assert_eq!(hit.header("authorization"), None);
}

// ---------------------------------------------------------------- masked fields

fn masked_fields(warnings: &[Diagnostic]) -> Vec<String> {
    warnings
        .iter()
        .filter(|d| d.code == "history.masked_fields")
        .map(|d| d.args.get("fields").cloned().unwrap_or_default())
        .collect()
}

/// `Typed`: credentials typed into a header, a query parameter, the bearer auth and
/// a JSON body field.
fn typed() -> Request {
    let mut r = request("Typed", "POST", "{{baseUrl}}/typed");
    r.params = vec![kv("api_key", "q-abc-123")];
    r.headers = vec![kv("X-Api-Key", "k-abc-123")];
    r.auth = bearer("lit-bearer-123");
    r.body = Body::raw(RawLang::Json, r#"{"user":"ann","password":"pw-abc-123"}"#);
    r
}

#[tokio::test]
async fn masked_fields_name_every_masked_place() {
    let srv = fixture();
    let t = typed();
    let id = t.id;
    let fx = Hx::open_extra(&srv.base, vec![t]).await;
    fx.send(id).await;
    let entry = fx.entry_of(id).await.id;

    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry)
        .await
        .unwrap();
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, Some("Typed copy".into()))
        .await
        .unwrap();
    for warnings in [&opened.warnings, &saved.warnings] {
        let fields = masked_fields(warnings);
        assert!(!fields.is_empty(), "{warnings:?}");
        assert!(
            fields.iter().any(|f| f.contains("headers.X-Api-Key")),
            "{fields:?}"
        );
    }
}

#[tokio::test]
async fn template_without_typed_credentials_has_no_masked_warning() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), entry)
        .await
        .unwrap();
    assert!(masked_fields(&opened.warnings).is_empty());
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, None)
        .await
        .unwrap();
    assert!(masked_fields(&saved.warnings).is_empty());
}

// ---------------------------------------------------------------- header diff

/// `/hdr`: fixed body, `Set-Cookie: sid=sess-<n>`, `X-Trace: <n>` for call n (1, 2, …),
/// and `X-Extra: 1` on the first call only.
fn header_route(calls: Arc<AtomicUsize>) -> impl Fn(&Hit) -> Reply + Send + Sync + 'static {
    move |hit: &Hit| match hit.path() {
        "/hdr" => {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            let reply = Reply::json(200, r#"{"ok":true}"#)
                .header("Set-Cookie", &format!("sid=sess-{n}"))
                .header("X-Trace", &n.to_string());
            if n == 1 {
                reply.header("X-Extra", "1")
            } else {
                reply
            }
        }
        _ => fixture_route(hit),
    }
}

fn changed(rows: &[DiffRow], kind: DiffKind) -> Vec<String> {
    let mut out: Vec<String> = rows
        .iter()
        .filter(|r| r.kind == kind)
        .map(|r| r.text.trim().to_string())
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn header_diff_uses_masked_lowercase_lines_and_counts_names() {
    let srv = serve(header_route(Arc::new(AtomicUsize::new(0))));
    let hdr = request("Hdr", "GET", "{{baseUrl}}/hdr");
    let id = hdr.id;
    let fx = Hx::open_extra(&srv.base, vec![hdr]).await;
    fx.send(id).await;
    fx.send(id).await;
    fx.idle().await;
    let page = fx
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(id),
            before: None,
            limit: 2,
        })
        .await
        .unwrap();
    let (newer, older) = (page.entries[0].id, page.entries[1].id);

    let view = fx
        .engine
        .response_diff(
            Id::new(),
            ResponseRef::History { id: newer },
            ResponseRef::History { id: older },
            DiffPart::Headers,
        )
        .await
        .unwrap()
        .expect("diff finished");
    assert_eq!(view.changed_headers, Some(2));
    let rows = fx
        .engine
        .response_diff_page(view.id, 0, 10_000)
        .await
        .unwrap()
        .rows;
    assert_eq!(
        changed(&rows, DiffKind::Delete),
        ["x-extra: 1", "x-trace: 1"]
    );
    assert_eq!(changed(&rows, DiffKind::Insert), ["x-trace: 2"]);
    assert!(
        rows.iter().any(|r| r
            .text
            .trim()
            .to_ascii_lowercase()
            .starts_with("set-cookie:")),
        "{rows:?}"
    );
    assert!(!rows.iter().any(|r| r.text.contains("sess-")), "{rows:?}");
}

#[tokio::test]
async fn header_diff_of_a_deleted_entry_is_missing() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let (_, sent) = fx.send(fx.ids.me).await;
    fx.engine.history_delete(vec![entry]).await.unwrap();
    assert_eq!(
        err_code(
            fx.engine
                .response_diff(
                    Id::new(),
                    ResponseRef::Snapshot {
                        id: sent.snapshot_id
                    },
                    ResponseRef::History { id: entry },
                    DiffPart::Headers,
                )
                .await
        ),
        "response.history_missing"
    );
}

// ---------------------------------------------------------------- store seeding

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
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

/// `cv-api` on an injected in-memory store holding `n` entries one second apart
/// (ending now); returns their ids, oldest first.
async fn seeded(base: &str, n: usize) -> (Hx, Arc<History>, Vec<Id>) {
    let h = Arc::new(History::memory().unwrap());
    let fx = Hx::open_store(base, h.clone() as Arc<dyn HistoryStore>).await;
    let end = now_ms();
    let mut ids = vec![];
    for i in 0..n {
        let started = end - (n - 1 - i) as i64 * 1_000;
        let e = entry(fx.ids.workspace, i, started);
        ids.push(e.id);
        h.insert(e, &HistorySettings::default(), started).unwrap();
    }
    (fx, h, ids)
}

// ---------------------------------------------------------------- search

fn names(entries: &[HistorySummary]) -> Vec<&str> {
    entries.iter().map(|e| e.request_name.as_str()).collect()
}

/// `cv-api` with `Echo` (`POST /echo` → `hello me`); Login, Me, Refresh token, Echo
/// sent in that order, plus one `billing` send on the same state.
async fn searched(base: &str) -> (Hx, Id, (Engine, Id, TempDir)) {
    let echo = request("Echo", "POST", "{{baseUrl}}/echo");
    let echo_id = echo.id;
    let fx = Hx::open_extra(base, vec![echo]).await;
    for id in [fx.ids.login, fx.ids.me, fx.ids.refresh, echo_id] {
        fx.send(id).await;
    }
    let other = billing(&fx, base, 1).await;
    fx.idle().await;
    (fx, echo_id, other)
}

#[tokio::test]
async fn text_search_matches_any_case_within_the_workspace() {
    let srv = fixture();
    let (fx, _, _billing) = searched(&srv.base).await;
    let lower = search(&fx.engine, Some("token")).await;
    assert_eq!(names(&lower), ["Refresh token", "Login"]);
    assert!(lower.iter().all(|e| e.workspace_id == fx.ids.workspace));
    let upper = search(&fx.engine, Some("TOKEN")).await;
    assert_eq!(
        upper.iter().map(|e| e.id).collect::<Vec<_>>(),
        lower.iter().map(|e| e.id).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn short_text_matches_url_and_name_only() {
    let srv = fixture();
    let (fx, echo, _billing) = searched(&srv.base).await;
    let hits = search(&fx.engine, Some("me")).await;
    assert_eq!(names(&hits), ["Me"], "Echo answers `hello me`");
    assert!(hits.iter().all(|e| e.request_id != echo));
}

#[tokio::test]
async fn empty_text_lists_the_workspace_newest_first() {
    let srv = fixture();
    let (fx, _, _billing) = searched(&srv.base).await;
    let all = list_all(&fx.engine).await;
    assert_eq!(names(&all), ["Echo", "Refresh token", "Me", "Login"]);
    assert_eq!(names(&search(&fx.engine, Some("")).await), names(&all));
}

#[tokio::test]
async fn secret_values_and_query_syntax_find_nothing() {
    let srv = fixture();
    let (fx, _, _billing) = searched(&srv.base).await;
    assert!(search(&fx.engine, Some(TOKEN)).await.is_empty());
    let page = fx
        .engine
        .history_list(HistoryQuery {
            text: Some("\"a\" OR b*".into()),
            ..query()
        })
        .await
        .expect("query syntax is not an error");
    assert!(page.entries.is_empty());
}

#[tokio::test]
async fn preview_is_the_matching_line_or_the_url_path() {
    let srv = fixture();
    let (fx, _, _billing) = searched(&srv.base).await;
    let hit = search(&fx.engine, Some("token")).await;
    let login = hit.iter().find(|e| e.request_name == "Login").unwrap();
    let squashed: String = login
        .preview
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(
        squashed.contains(r#""access_token":"***""#),
        "{}",
        login.preview
    );
    assert!(login.preview.chars().count() <= 160);
    let all = list_all(&fx.engine).await;
    let login = all.iter().find(|e| e.request_name == "Login").unwrap();
    assert_eq!(login.preview, "/auth/login");

    let header = search(&fx.engine, Some("x-request-id")).await;
    assert_eq!(names(&header), ["Me"]);
    assert_eq!(header[0].preview.to_ascii_lowercase(), "x-request-id: 1");
}

#[tokio::test]
async fn only_the_first_64_kib_of_a_body_is_searched() {
    let srv = fixture();
    let far = request("Far", "GET", "{{baseUrl}}/far");
    let near = request("Near", "GET", "{{baseUrl}}/near");
    let (far_id, near_id) = (far.id, near.id);
    let fx = Hx::open_extra(&srv.base, vec![far, near]).await;
    fx.send(far_id).await;
    fx.send(near_id).await;
    fx.idle().await;
    assert!(search(&fx.engine, Some("zzfarmarker")).await.is_empty());
    let near = search(&fx.engine, Some("zznearmarker")).await;
    assert_eq!(near.len(), 1);
    assert_eq!(near[0].request_id, near_id);
}

#[tokio::test]
async fn pages_follow_the_cursor_without_overlap() {
    let srv = fixture();
    let (fx, _h, ids) = seeded(&srv.base, 120).await;
    let page = |before| HistoryQuery {
        before,
        limit: 50,
        ..query()
    };
    let p1 = fx.engine.history_list(page(None)).await.unwrap();
    assert_eq!(p1.entries.len(), 50);
    assert!(p1.next.is_some());
    let p2 = fx.engine.history_list(page(p1.next)).await.unwrap();
    assert_eq!(p2.entries.len(), 50);
    let p3 = fx.engine.history_list(page(p2.next)).await.unwrap();
    assert_eq!(p3.entries.len(), 20);
    assert!(p3.next.is_none());
    let seen: Vec<Id> = [p1.entries, p2.entries, p3.entries]
        .into_iter()
        .flatten()
        .map(|e| e.id)
        .collect();
    assert_eq!(seen.iter().collect::<BTreeSet<_>>().len(), 120);
    assert_eq!(seen, ids.into_iter().rev().collect::<Vec<_>>());
}

#[tokio::test]
async fn limit_is_clamped_to_50_and_200() {
    let srv = fixture();
    let (fx, _h, _) = seeded(&srv.base, 250).await;
    let with = |limit| HistoryQuery { limit, ..query() };
    let zero = fx.engine.history_list(with(0)).await.unwrap();
    assert_eq!(zero.entries.len(), 50);
    let big = fx.engine.history_list(with(300)).await.unwrap();
    assert_eq!(big.entries.len(), 200);
}

// ---------------------------------------------------------------- get / delete / events

#[tokio::test]
async fn get_returns_the_full_entry_and_unknown_is_not_found() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let id = fx.entry_of(fx.ids.me).await.id;
    let e = fx.engine.history_get(id).await.unwrap();
    assert_eq!(e.summary.id, id);
    assert_eq!(e.request.id, fx.ids.me);
    assert_eq!(e.request.name, "Me");
    let sent = e.sent.expect("sent request");
    assert_eq!(sent.method, "GET");
    assert!(sent.url.ends_with("/me"), "{}", sent.url);
    assert!(matches!(e.request_body, HistoryBody::None));
    assert_eq!(e.response.expect("stored response").status, 200);
    assert_eq!(
        err_code(fx.engine.history_get(Id::new()).await),
        "history.not_found"
    );
}

#[tokio::test]
async fn delete_counts_removed_entries_and_drops_their_text() {
    let srv = fixture();
    let uniq = request("Uniq", "GET", "{{baseUrl}}/zqxuniqpath");
    let uniq_id = uniq.id;
    let fx = Hx::open_extra(&srv.base, vec![uniq]).await;
    fx.send(uniq_id).await;
    fx.send(fx.ids.me).await;
    let a = fx.entry_of(uniq_id).await.id;
    assert_eq!(search(&fx.engine, Some("zqxuniqpath")).await.len(), 1);

    assert_eq!(fx.engine.history_delete(vec![Id::new()]).await.unwrap(), 0);
    assert_eq!(fx.all().await.len(), 2);
    assert_eq!(fx.engine.history_delete(vec![a]).await.unwrap(), 1);
    assert_eq!(
        err_code(fx.engine.history_get(a).await),
        "history.not_found"
    );
    assert!(search(&fx.engine, Some("zqxuniqpath")).await.is_empty());
    assert_eq!(fx.all().await.len(), 1);
}

#[tokio::test]
async fn every_change_raises_the_revision() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    let mut rx = fx.engine.shared().subscribe_history();
    let mut last = 0u64;
    // Drains the pending events: at least one, each revision above the one before.
    let mut next = |rx: &mut tokio::sync::broadcast::Receiver<HistoryChanged>| {
        let mut seen = 0;
        while let Ok(ev) = rx.try_recv() {
            assert!(ev.revision > last, "revision {} after {last}", ev.revision);
            last = ev.revision;
            seen += 1;
        }
        assert!(seen > 0, "no HistoryChanged");
    };
    fx.send(fx.ids.me).await;
    fx.idle().await;
    next(&mut rx);
    fx.send(fx.ids.login).await;
    fx.idle().await;
    next(&mut rx);
    let me = fx.entry_of(fx.ids.me).await.id;
    fx.engine.history_delete(vec![me]).await.unwrap();
    next(&mut rx);
    fx.engine
        .history_clear(HistoryClearScope::Workspace)
        .await
        .unwrap();
    next(&mut rx);
}

// ---------------------------------------------------------------- open / view

/// `Dead`: an absolute URL on a closed port, so its entry is `failed`.
fn dead() -> Request {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    request("Dead", "GET", &format!("http://{addr}/x"))
}

#[tokio::test]
async fn open_makes_an_unsaved_draft_with_the_stored_response() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let before = files(fx.root());
    let view_id = Id::new().to_string();
    let opened = fx.engine.history_open(&view_id, entry).await.unwrap();

    let draft = &opened.draft.request;
    assert_ne!(draft.id, fx.ids.me);
    assert_eq!(draft.name, "Me");
    let auth = draft
        .headers
        .iter()
        .find(|h| h.key == "Authorization")
        .unwrap();
    assert_eq!(auth.value, "Bearer {{token}}");
    assert_eq!(files(fx.root()), before, "files written in the workspace");
    assert_eq!(opened.parent_id, Some(fx.ids.auth));

    let view = opened.view.expect("stored response");
    assert_eq!(view.status, 200);
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: entry,
            truncated: false
        }
    );
    assert!(view_text(&fx.engine, &view_id).await.contains("42"));
    fx.engine.close_response(&view_id);
    assert!(
        fx.engine
            .response_text(&view_id, TextMode::Raw, 0, 10)
            .await
            .is_err(),
        "viewer still held after close"
    );
}

#[tokio::test]
async fn failed_entries_open_without_a_view() {
    let srv = fixture();
    let d = dead();
    let dead_id = d.id;
    let fx = Hx::open_extra(&srv.base, vec![d]).await;
    assert!(fx.send_tab(&Id::new().to_string(), dead_id).await.is_err());
    let failed = fx.entry_of(dead_id).await.id;
    let opened = fx
        .engine
        .history_open(&Id::new().to_string(), failed)
        .await
        .unwrap();
    assert!(opened.view.is_none());
    assert_eq!(opened.draft.request.name, "Dead");
    assert!(
        fx.engine
            .history_view(&Id::new().to_string(), failed)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn view_makes_no_draft_and_unknown_is_not_found() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.login).await;
    let login = fx.entry_of(fx.ids.login).await.id;
    let dirty = fx.engine.dirty_requests().await;
    let view_id = Id::new().to_string();
    let view = fx
        .engine
        .history_view(&view_id, login)
        .await
        .unwrap()
        .expect("stored response");
    assert_eq!(
        view.source,
        ResponseSource::History {
            history_id: login,
            truncated: false
        }
    );
    assert!(
        view_text(&fx.engine, &view_id)
            .await
            .contains("access_token")
    );
    assert_eq!(fx.engine.dirty_requests().await, dirty, "a draft was made");
    assert_eq!(
        err_code(
            fx.engine
                .history_view(&Id::new().to_string(), Id::new())
                .await
        ),
        "history.not_found"
    );
}

// ---------------------------------------------------------------- history_save

#[tokio::test]
async fn history_save_writes_a_new_request_under_the_parent() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, Some("Me copy".into()))
        .await
        .unwrap();
    assert_ne!(saved.request_id, fx.ids.me);
    assert_eq!(
        fx.engine
            .request(saved.request_id)
            .await
            .unwrap()
            .request
            .name,
        "Me copy"
    );
    assert!(
        requests_under(&fx, fx.ids.auth)
            .await
            .contains(&(saved.request_id, "Me copy".to_string()))
    );
    let file = fx.engine.item_file(saved.request_id).unwrap();
    let yaml = fs::read_to_string(&file).unwrap();
    assert!(yaml.contains("Bearer {{token}}"), "{yaml}");
}

#[tokio::test]
async fn history_save_keeps_masked_values_and_the_original() {
    let srv = fixture();
    let t = typed();
    let id = t.id;
    let fx = Hx::open_extra(&srv.base, vec![t]).await;
    fx.send(id).await;
    let original = fx.engine.item_file(id).unwrap();
    let before = fs::read(&original).unwrap();
    let entry = fx.entry_of(id).await.id;
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, Some("Typed copy".into()))
        .await
        .unwrap();
    assert_eq!(masked_fields(&saved.warnings).len(), 1);
    let yaml = fs::read_to_string(fx.engine.item_file(saved.request_id).unwrap()).unwrap();
    assert!(yaml.contains("***"), "{yaml}");
    assert!(!yaml.contains("k-abc-123"), "{yaml}");
    assert_eq!(fs::read(&original).unwrap(), before, "original changed");
}

#[tokio::test]
async fn history_save_under_an_unknown_parent_writes_nothing() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let entry = fx.entry_of(fx.ids.me).await.id;
    let before = files(fx.root());
    assert_eq!(
        err_code(
            fx.engine
                .history_save(entry, Id::new(), Some("Lost".into()))
                .await
        ),
        "history.parent_missing"
    );
    assert_eq!(files(fx.root()).len(), before.len());
}

#[tokio::test]
async fn history_save_with_a_taken_name_adds_a_second_request() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    fx.send(fx.ids.me).await;
    let me_file = fx.engine.item_file(fx.ids.me).unwrap();
    let before = fs::read(&me_file).unwrap();
    let entry = fx.entry_of(fx.ids.me).await.id;
    let saved = fx
        .engine
        .history_save(entry, fx.ids.auth, Some("Me".into()))
        .await
        .unwrap();
    assert_ne!(saved.request_id, fx.ids.me);
    let file = fx.engine.item_file(saved.request_id).unwrap();
    assert_ne!(file, me_file);
    let under = requests_under(&fx, fx.ids.auth).await;
    assert!(under.contains(&(saved.request_id, "Me".to_string())));
    assert!(under.contains(&(fx.ids.me, "Me".to_string())));
    assert_eq!(
        fx.engine
            .request(saved.request_id)
            .await
            .unwrap()
            .request
            .name,
        "Me"
    );
    assert_eq!(fs::read(&me_file).unwrap(), before, "old Me changed");
}

// ---------------------------------------------------------------- compare

/// `/exp`: pretty JSON whose `expires_in` is 900 on the first call, 3600 after;
/// `/fixed`: one fixed body and fixed headers.
fn compare_route(calls: Arc<AtomicUsize>) -> impl Fn(&Hit) -> Reply + Send + Sync + 'static {
    move |hit: &Hit| match hit.path() {
        "/exp" => {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            let expires = if n == 0 { 900 } else { 3600 };
            Reply::json(
                200,
                &format!(
                    "{{\n  \"token_type\": \"Bearer\",\n  \"expires_in\": {expires},\n  \"scope\": \"read\"\n}}"
                ),
            )
        }
        "/fixed" => Reply::json(200, "{\n  \"ok\": true\n}").header("X-Request-Id", "7"),
        _ => fixture_route(hit),
    }
}

struct Cmp {
    _srv: Server,
    fx: Hx,
    exp: Id,
    fixed: Id,
}

async fn cmp() -> Cmp {
    let srv = serve(compare_route(Arc::new(AtomicUsize::new(0))));
    let exp = request("Exp", "GET", "{{baseUrl}}/exp");
    let fixed = request("Fixed", "GET", "{{baseUrl}}/fixed");
    let ids = (exp.id, fixed.id);
    let fx = Hx::open_extra(&srv.base, vec![exp, fixed]).await;
    Cmp {
        _srv: srv,
        fx,
        exp: ids.0,
        fixed: ids.1,
    }
}

impl Cmp {
    /// Sends `id` twice; returns (older entry, newer entry).
    async fn twice(&self, id: Id) -> (Id, Id) {
        self.fx.send(id).await;
        self.fx.send(id).await;
        self.fx.idle().await;
        let page = self
            .fx
            .engine
            .history_list(HistoryQuery {
                request_id: Some(id),
                limit: 2,
                ..query()
            })
            .await
            .unwrap();
        (page.entries[1].id, page.entries[0].id)
    }

    async fn diff(
        &self,
        current: ResponseRef,
        baseline: ResponseRef,
        part: DiffPart,
    ) -> (TransformView, Vec<DiffRow>) {
        let view = self
            .fx
            .engine
            .response_diff(Id::new(), current, baseline, part)
            .await
            .unwrap()
            .expect("diff finished");
        let rows = self
            .fx
            .engine
            .response_diff_page(view.id, 0, 10_000)
            .await
            .unwrap()
            .rows;
        (view, rows)
    }
}

fn trimmed(rows: &[DiffRow], kind: DiffKind) -> Vec<String> {
    rows.iter()
        .filter(|r| r.kind == kind)
        .map(|r| r.text.trim().trim_end_matches(',').to_string())
        .collect()
}

#[tokio::test]
async fn request_history_lists_the_newest_up_to_the_limit() {
    let c = cmp().await;
    for _ in 0..12 {
        c.fx.send(c.fx.ids.login).await;
    }
    c.fx.send(c.fx.ids.me).await;
    c.fx.idle().await;
    let page =
        c.fx.engine
            .history_list(HistoryQuery {
                request_id: Some(c.fx.ids.login),
                limit: 10,
                ..query()
            })
            .await
            .unwrap();
    assert_eq!(page.entries.len(), 10);
    let newest: Vec<Id> = list_all(&c.fx.engine)
        .await
        .into_iter()
        .filter(|e| e.request_id == c.fx.ids.login)
        .take(10)
        .map(|e| e.id)
        .collect();
    assert_eq!(
        page.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        newest
    );
}

#[tokio::test]
async fn body_diff_of_two_stored_responses() {
    let c = cmp().await;
    let (b, a) = c.twice(c.exp).await;
    let (_, rows) = c
        .diff(
            ResponseRef::History { id: a },
            ResponseRef::History { id: b },
            DiffPart::Body,
        )
        .await;
    assert_eq!(trimmed(&rows, DiffKind::Delete), [r#""expires_in": 900"#]);
    assert_eq!(trimmed(&rows, DiffKind::Insert), [r#""expires_in": 3600"#]);
}

#[tokio::test]
async fn identical_responses_have_no_changes() {
    let c = cmp().await;
    let (b, a) = c.twice(c.fixed).await;
    for part in [DiffPart::Body, DiffPart::Headers] {
        let (view, rows) = c
            .diff(
                ResponseRef::History { id: a },
                ResponseRef::History { id: b },
                part,
            )
            .await;
        assert!(trimmed(&rows, DiffKind::Insert).is_empty(), "{rows:?}");
        assert!(trimmed(&rows, DiffKind::Delete).is_empty(), "{rows:?}");
        if part == DiffPart::Headers {
            assert_eq!(view.changed_headers, Some(0));
        }
    }
}

#[tokio::test]
async fn body_diff_against_a_deleted_entry_is_missing() {
    let c = cmp().await;
    let (b, a) = c.twice(c.fixed).await;
    c.fx.engine.history_delete(vec![b]).await.unwrap();
    assert_eq!(
        err_code(
            c.fx.engine
                .response_diff(
                    Id::new(),
                    ResponseRef::History { id: a },
                    ResponseRef::History { id: b },
                    DiffPart::Body,
                )
                .await
        ),
        "response.history_missing"
    );
}

#[tokio::test]
async fn tab_snapshot_diffs_against_a_stored_response() {
    let c = cmp().await;
    c.fx.send(c.exp).await;
    let first = c.fx.entry_of(c.exp).await.id;
    let (_, view) = c.fx.send(c.exp).await;
    let (_, rows) = c
        .diff(
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            ResponseRef::History { id: first },
            DiffPart::Body,
        )
        .await;
    assert_eq!(trimmed(&rows, DiffKind::Delete), [r#""expires_in": 900"#]);
    assert_eq!(trimmed(&rows, DiffKind::Insert), [r#""expires_in": 3600"#]);
}

// ---------------------------------------------------------------- settings

#[tokio::test]
async fn lowering_max_entries_prunes_once_idle() {
    let srv = fixture();
    let (fx, _h, ids) = seeded(&srv.base, 150).await;
    assert_eq!(list_all(&fx.engine).await.len(), 150);
    let snap = fx.engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_entries = 100;
    fx.engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    fx.idle().await;
    let left: Vec<Id> = list_all(&fx.engine).await.iter().map(|e| e.id).collect();
    assert_eq!(
        left,
        ids.iter().rev().take(100).copied().collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn out_of_range_history_limits_are_refused() {
    let srv = fixture();
    let fx = Hx::open(&srv.base).await;
    type Case = (&'static str, fn(&mut HistorySettings), u64, u64);
    let cases: [Case; 4] = [
        ("max_days", |h| h.max_days = 0, 1, 365),
        ("per_request", |h| h.per_request = 1, 2, 50),
        ("max_entries", |h| h.max_entries = 50_001, 1, 50_000),
        (
            "max_body_bytes",
            |h| h.max_body_bytes = 512,
            1_024,
            10_485_760,
        ),
    ];
    for (field, set, min, max) in cases {
        let snap = fx.engine.user_settings_snapshot();
        let mut settings = snap.settings.clone();
        set(&mut settings.history);
        let err = match fx.engine.set_user_settings_checked(settings, snap.revision) {
            Ok(_) => panic!("{field} out of range accepted"),
            Err(e) => e,
        };
        assert_eq!(err.code(), "settings.invalid_history_limit", "{field}");
        let args = err.args();
        assert_eq!(args.get("field").map(String::as_str), Some(field));
        assert_eq!(args.get("min"), Some(&min.to_string()), "{field}");
        assert_eq!(args.get("max"), Some(&max.to_string()), "{field}");
        let after = fx.engine.user_settings_snapshot();
        assert_eq!(after.revision, snap.revision, "{field}: revision moved");
        assert_eq!(after.settings, snap.settings, "{field}: settings changed");
    }
}
