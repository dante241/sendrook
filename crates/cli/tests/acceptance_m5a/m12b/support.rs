//! Shared fixture of the `sendrook mcp` clauses: machine E whose data folder is the
//! `SENDROOK_DATA_DIR` of the binary (settings with the server port set to a closed
//! port), server S, workspaces W (trusted) and U (not trusted) of the `Shop` shape, the
//! waiting asker K, the fake workspaces F, and server A over Toolbox X with token T. Async
//! work runs on the engine's runtime (`Engine::runtime_handle`): this crate has no tokio.

#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use assert_cmd::Command;
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::BoxFuture;
use sendrook_mcp_server::{
    Activity, Decision, McpServer, PermissionAsk, PermissionAsker, Toolbox, Tools, Workspaces,
};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, McpServerSettings, NewItem, ParentRef, RawLang,
    RequestEdit, SecretScope, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::ai::{EchoServer, closed_port};
use serde_json::{Value, json};
use tempfile::TempDir;

pub const SECRET: &str = "s3cret";
pub const MODERN: &str = "2026-07-28";
pub const CLIENT: &str = "probe-client";
/// Bound of every wait of the suite.
pub const WAIT: Duration = Duration::from_secs(5);

pub fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{}: {e} {:?}", e.code(), e.args()))
}

/// Polls `f` every 10 ms until it holds, at most `within`.
pub fn until(what: &str, within: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + within;
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Body of M(method, params) with id `id`.
pub fn modern_body(id: u64, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": CLIENT, "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

pub fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

pub fn initialize(id: u64, v: &str) -> Value {
    rpc(
        id,
        "initialize",
        json!({"protocolVersion": v, "capabilities": {},
            "clientInfo": {"name": CLIENT, "version": "1"}}),
    )
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

/// One line per message.
pub fn lines(msgs: &[Value]) -> String {
    msgs.iter().map(|m| format!("{m}\n")).collect()
}

/// Output lines parsed as JSON (panics on a line that is not).
pub fn parsed(text: &str) -> Vec<Value> {
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l:?}")))
        .collect()
}

/// A shared in-memory writer.
#[derive(Clone, Default)]
pub struct Out(pub Arc<Mutex<Vec<u8>>>);

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Out {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

// ---------------------------------------------------------------- workspaces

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

async fn add(e: &Engine, parent: ParentRef, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = must(e.create_item(parent, NewItem::Request, name, None).await);
    for edit in edits {
        must(e.edit_request(id, edit).await);
    }
    must(e.save_request(id).await);
    id
}

/// Workspace `<dir>` of the `Shop` shape: `Dev` (selected, `base = <S>`, secret token),
/// collection `Shop` → folder `Auth` → `Post JSON`, then `Get uuid`.
async fn shop(e: &Engine, root: &Path, s_url: &str, trusted: bool) -> (Id, Id) {
    must(
        e.create_workspace(root, "Shop", WorkspaceTemplate::Empty)
            .await,
    );
    let revision = must(e.environments().await).revision;
    let snap = must(e.create_environment("Dev".into(), revision).await);
    let mut dev = (snap.environments.into_iter())
        .find(|v| v.name == "Dev")
        .unwrap();
    dev.variables = vec![var("base", s_url, false), var("token", "", true)];
    let dev_id = dev.id;
    must(e.save_environment(dev, snap.revision).await);
    must(
        e.secret_set(
            SecretScope::Environment { id: dev_id },
            "token".into(),
            SECRET.into(),
        )
        .await,
    );
    must(e.select_environment(Some(dev_id)).await);
    let (coll, _) = must(
        e.create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let (auth, _) = must(
        e.create_item(ParentRef::Collection(coll), NewItem::Folder, "Auth", None)
            .await,
    );
    let post_json = add(
        e,
        ParentRef::Folder(auth),
        "Post JSON",
        vec![
            RequestEdit::Method("POST".into()),
            RequestEdit::Url("{{base}}/post?api_key=k-query-1".into()),
            RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", "k-header-1")]),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Extra::new(),
            })),
            RequestEdit::Body(Body::Raw {
                lang: RawLang::Json,
                text: r#"{"name":"Sendrook"}"#.into(),
                extra: Extra::new(),
            }),
        ],
    )
    .await;
    add(
        e,
        ParentRef::Collection(coll),
        "Get uuid",
        vec![RequestEdit::Url("{{base}}/uuid".into())],
    )
    .await;
    let decision = match trusted {
        true => TrustDecision::Trust,
        false => TrustDecision::Revoke,
    };
    must(e.set_workspace_trust(decision).await);
    (auth, post_json)
}

// ---------------------------------------------------------------- fakes

/// Fake workspaces F.
pub struct Ws(pub Vec<(PathBuf, Arc<Engine>)>);

impl Workspaces for Ws {
    fn trusted(&self) -> Vec<PathBuf> {
        self.0.iter().map(|(r, _)| r.clone()).collect()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        let found = (self.0.iter())
            .find(|(r, _)| r == root)
            .map(|(_, e)| Arc::clone(e));
        let id = root.display().to_string();
        Box::pin(async move { found.ok_or(EngineError::McpServerNotFound { id }) })
    }
}

/// Asker K with an empty script: every ask waits for the cancel of its call.
#[derive(Default)]
pub struct Waiter {
    pub asks: Mutex<Vec<PermissionAsk>>,
    cancelled: AtomicBool,
}

impl Waiter {
    pub fn asked(&self) -> usize {
        self.asks.lock().unwrap().len()
    }

    pub fn saw_cancel(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

impl PermissionAsker for Waiter {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        Box::pin(async move {
            self.asks.lock().unwrap().push(ask);
            cancel.cancelled().await;
            self.cancelled.store(true, Ordering::SeqCst);
            Decision::Deny
        })
    }
}

// ---------------------------------------------------------------- the fixture

pub struct Fx {
    _tmp: TempDir,
    pub base: PathBuf,
    pub home: PathBuf,
    /// `SENDROOK_DATA_DIR` of the binary; `settings.json` lives here.
    pub data: PathBuf,
    pub w: PathBuf,
    pub u: PathBuf,
    pub w_engine: Arc<Engine>,
    pub post_json: Id,
    pub s: EchoServer,
    pub k: Arc<Waiter>,
    pub server: Option<Arc<McpServer>>,
    pub port: u16,
    pub token: String,
}

impl Fx {
    /// Machine E with W and U; server A only when `with_server`.
    pub fn new(with_server: bool) -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        let (home, data) = (base.join("home"), base.join("data"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&data).unwrap();
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let options = SharedOptions {
            settings_path: Some(data.join("settings.json")),
            data_dir: Some(data.clone()),
            secret_store: Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        let shared = EngineShared::new(options).unwrap();
        let (w_engine, u_engine) = (
            Engine::with_shared(Arc::clone(&shared)),
            Engine::with_shared(shared),
        );
        let rt = w_engine.runtime_handle();
        let (w, u) = (base.join("w"), base.join("u"));
        let (s, post_json) = rt.block_on(async {
            let s = EchoServer::start().await;
            let (_, post_json) = shop(&w_engine, &w, &s.url(), true).await;
            shop(&u_engine, &u, &s.url(), false).await;
            (s, post_json)
        });
        let snap = w_engine.user_settings_snapshot();
        let mut settings = snap.settings;
        settings.mcp_server.port = closed_port();
        must(w_engine.set_user_settings_checked(settings, snap.revision));
        let (w_engine, u_engine) = (Arc::new(w_engine), Arc::new(u_engine));
        let k = Arc::new(Waiter::default());
        let mut fx = Fx {
            _tmp: tmp,
            base,
            home,
            data,
            w: w.clone(),
            u: u.clone(),
            w_engine: Arc::clone(&w_engine),
            post_json,
            s,
            k: Arc::clone(&k),
            server: None,
            port: 0,
            token: String::new(),
        };
        if with_server {
            let ws = Ws(vec![(w, w_engine), (u, u_engine)]);
            let act = Arc::new(Activity::new());
            let tools: Arc<dyn Tools> = Arc::new(Toolbox::new(
                Arc::new(ws),
                k as Arc<dyn PermissionAsker>,
                Arc::clone(&act),
            ));
            let server = McpServer::new(tools, Arc::new(MemoryStore::default()), act);
            let settings = McpServerSettings {
                enabled: true,
                ..McpServerSettings::default()
            };
            let (status, token) = rt.block_on(async {
                let status = server.apply(&settings, Some(0)).await;
                (status, server.token().await)
            });
            let addr = status.addr.expect("server A listening");
            fx.port = addr.strip_prefix("127.0.0.1:").unwrap().parse().unwrap();
            fx.token = must(token);
            fx.server = Some(server);
        }
        fx
    }

    /// Runs `f` on the engine's runtime.
    pub fn block_on<F: Future>(&self, f: F) -> F::Output {
        self.w_engine.runtime_handle().block_on(f)
    }

    /// Stops server A.
    pub fn stop(&self) {
        let server = Arc::clone(self.server.as_ref().unwrap());
        self.block_on(async move { server.stop().await });
    }

    /// `{workspace: W, request_id: Post JSON}`.
    pub fn post_json_on_w(&self) -> Value {
        json!({"workspace": self.w, "request_id": self.post_json.to_string()})
    }

    /// The binary with HOME, the XDG / AppData folders and the data folder inside E and
    /// no keychain.
    pub fn sendrook(&self) -> Command {
        let home = &self.home;
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", &self.data)
            .timeout(Duration::from_secs(60));
        cmd
    }
}
