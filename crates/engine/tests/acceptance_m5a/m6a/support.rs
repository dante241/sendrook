//! Shared fixture of the load suite ("Fixture chung"): the local server that records every
//! request before it answers (`/ok`, `/status/<n>`, `/slow` after 1.2 s, `/login` setting
//! `sid=<k>`, `/me` echoing its `Cookie`, `/echo` answering its headers as JSON, `POST
//! /token` an OAuth 2.0 token reply), the `load-api` workspace (collection `Load`, folder
//! `Session`, environments `Local`, `Remote` and `Vault` (secret `baseUrl`, unset);
//! collection `More` → `OAuth` (client
//! credentials, token URL on the server), `RemoteDep` (remote host, pre-request script),
//! `Chained` (local, refs `RemoteDep`), `SecretHost` (host = secret `remoteHost` of
//! `Local`, unset), empty folder `Empty`) written in a temp folder and trusted, its
//! untrusted copy, an engine with a data dir (history + cookie jar on disk), a locked
//! secret store, and the load runners that collect every `LoadEvent`. The runner tests
//! compile this file too.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, AuthPlacement, Collection, Extra, Id, Item,
    LoadBucket, LoadConfig, LoadEvent, LoadOptions, LoadPlan, LoadReport, LoadThresholds,
    OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, RunTarget, SecretScope, SendContext, TrustDecision,
    Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::{MemoryStore, SecretError, SecretStore};
use tempfile::TempDir;

pub use super::reports::*;
pub use crate::support::*;

/// Host of the `Remote` environment.
pub const REMOTE_HOST: &str = "sendrook-remote.invalid";
pub const REMOTE_BASE: &str = "http://sendrook-remote.invalid";
pub const SCRIPTED_PRE: &str = "pm.request.headers.add({key: 'X-Script', value: '1'})";

// ---------------------------------------------------------------- server

/// The fixture server (see the module docs).
pub fn load_server() -> Server {
    let logins = AtomicUsize::new(0);
    serve(move |hit| {
        let path = hit.path();
        if let Some(n) = path.strip_prefix("/status/") {
            let n: u16 = n.parse().unwrap_or(500);
            return Reply::json(n, &format!(r#"{{"code":{n}}}"#));
        }
        match path {
            "/ok" => Reply::json(200, r#"{"ok":true}"#),
            "/token" => Reply::json(
                200,
                r#"{"access_token":"tok-1","token_type":"Bearer","expires_in":3600}"#,
            ),
            "/slow" => Reply::json(200, r#"{"ok":true}"#).delayed(Duration::from_millis(1200)),
            "/login" => {
                let k = logins.fetch_add(1, Ordering::SeqCst) + 1;
                Reply::json(200, "{}").header("Set-Cookie", &format!("sid={k}; Path=/"))
            }
            "/me" => Reply::new(200, hit.header("cookie").unwrap_or_default()),
            "/echo" => {
                let headers: serde_json::Map<String, serde_json::Value> = hit
                    .headers
                    .iter()
                    .map(|(k, v)| (k.to_lowercase(), v.as_str().into()))
                    .collect();
                Reply::json(200, &serde_json::Value::Object(headers).to_string())
            }
            _ => Reply::new(404, ""),
        }
    })
}

/// `(name lower-cased, value)` of the headers of `hit`, sorted, without `cookie`.
pub fn header_set(hit: &Hit) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = hit
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "cookie")
        .collect();
    all.sort();
    all
}

// ---------------------------------------------------------------- load-api

#[derive(Clone, Copy, Debug)]
pub struct LoadIds {
    pub local: Id,
    pub remote: Id,
    pub load: Id,
    pub ok: Id,
    pub slow: Id,
    pub echo: Id,
    pub key: Id,
    pub err500: Id,
    pub assert404: Id,
    pub scripted: Id,
    pub prompted: Id,
    pub strict: Id,
    pub session: Id,
    pub me: Id,
    pub login: Id,
}

pub fn status_eq_200() -> Assertion {
    Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }
}

pub fn load_model(base: &str) -> (Workspace, LoadIds) {
    let ok = request("Ok", "GET", &at("/ok"));
    let slow = request("Slow", "GET", &at("/slow"));
    let mut echo = with_headers(
        request("Echo", "GET", &at("/echo")),
        &[("X-Env", "{{envVal}}")],
    );
    echo.auth = bearer("{{token}}");
    let key = request("Key", "GET", &at("/ok?api_key=abc123"));
    let err500 = request("Err500", "GET", &at("/status/500"));
    let mut assert404 = request("Assert404", "GET", &at("/status/404"));
    assert404.assertions = vec![status_eq_200()];
    let scripted = scripted(request("Scripted", "GET", &at("/echo")), pre(SCRIPTED_PRE));
    let prompted = request("Prompted", "GET", &at("/ok?o={{order_id}}"));
    let strict = request("Strict", "GET", &at("/ok?x={{nope}}"));
    let me = request("Me", "GET", &at("/me"));
    let login = request("Login", "GET", &at("/login"));
    let session = folder(
        "Session",
        vec![Item::Request(me.clone()), Item::Request(login.clone())],
    );
    let mut items: Vec<Item> = [
        &ok, &slow, &echo, &key, &err500, &assert404, &scripted, &prompted, &strict,
    ]
    .into_iter()
    .map(|r| Item::Request(r.clone()))
    .collect();
    items.push(Item::Folder(session.clone()));
    let load = collection("Load", items);
    let mut local = environment(
        "Local",
        vec![
            var("baseUrl", base),
            var("envVal", "e1"),
            secret_var("token"),
            var_prompt("order_id", ""),
        ],
    );
    let remote = environment("Remote", vec![var("baseUrl", REMOTE_BASE)]);
    local.variables.push(secret_var("remoteHost"));
    let ids = LoadIds {
        local: local.id,
        remote: remote.id,
        load: load.id,
        ok: ok.id,
        slow: slow.id,
        echo: echo.id,
        key: key.id,
        err500: err500.id,
        assert404: assert404.id,
        scripted: scripted.id,
        prompted: prompted.id,
        strict: strict.id,
        session: session.id,
        me: me.id,
        login: login.id,
    };
    let mut ws = workspace(vec![load, more_collection()]);
    ws.name = "load-api".into();
    let vault = environment("Vault", vec![secret_var("baseUrl")]);
    ws.environments = vec![local, remote, vault];
    (ws, ids)
}

/// Collection `More` of [`load_model`].
fn more_collection() -> Collection {
    let mut oauth = request("OAuth", "GET", &at("/ok"));
    oauth.auth = Auth::Oauth2(OAuth2Auth {
        grant: OAuth2Grant::ClientCredentials,
        token_url: at("/token"),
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
    let dep = request("RemoteDep", "GET", &format!("{REMOTE_BASE}/dep"));
    let chained = "/ok?d={{response(\"RemoteDep\", \"missing\").status}}";
    let items = vec![
        Item::Request(oauth),
        Item::Request(scripted(dep, pre("pm.variables.set('x', '1')"))),
        Item::Request(request("Chained", "GET", &at(chained))),
        Item::Request(request("SecretHost", "GET", "http://{{remoteHost}}/ok")),
        Item::Folder(folder("Empty", vec![])),
    ];
    collection("More", items)
}

/// A store that is locked for every key.
pub struct LockedStore;

impl SecretStore for LockedStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Locked)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }
}

// ---------------------------------------------------------------- fixture

/// The open, trusted `load-api` (`Local` selected, `token` = `s3cret`) under `tmp/load-api`.
pub struct Lx {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub engine: Engine,
    pub ws_id: Id,
    pub ids: LoadIds,
    /// The model written under `root`.
    pub ws: Workspace,
}

pub async fn load_fx() -> Lx {
    let server = load_server();
    let (ws, ids) = load_model(&server.base);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("load-api");
    fs::create_dir_all(&root).unwrap();
    save_workspace(&root, &ws);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), Limits::default())).unwrap(),
    );
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.local)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.local },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Lx {
        tmp,
        root,
        data,
        store,
        server,
        engine,
        ws_id: ws.id,
        ids,
        ws,
    }
}

/// How a load is cancelled.
pub enum Stop {
    /// Once the server received a request on this path.
    Arrival(&'static str),
    /// This long after the start.
    After(Duration),
}

/// A finished load: its result, every event and, when cancelled, the time from the cancel
/// to the return.
pub struct Ran {
    pub result: Result<LoadReport, EngineError>,
    pub events: Vec<LoadEvent>,
    pub after_cancel: Option<Duration>,
}

impl Ran {
    pub fn report(&self) -> &LoadReport {
        self.result.as_ref().expect("load_test failed")
    }
}

impl Lx {
    /// A new engine over the same data dir with a locked secret store, `load-api` open.
    pub async fn locked_engine(&self) -> Engine {
        let engine = Engine::with_shared(
            EngineShared::new(SharedOptions {
                secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                    Arc::new(LockedStore) as Arc<dyn SecretStore>,
                )),
                ..team_options(&self.store, self.data.path(), Limits::default())
            })
            .unwrap(),
        );
        engine.open_workspace(&self.root).await.unwrap();
        engine
            .select_environment(Some(self.ids.local))
            .await
            .unwrap();
        engine
    }

    /// Opens a copy of the workspace in another folder (not trusted) on the same engine.
    pub async fn open_copy(&self) -> TempDir {
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("load-api");
        copy_tree(&self.root, &copy);
        self.engine.open_workspace(&copy).await.unwrap();
        self.engine
            .select_environment(Some(self.ids.local))
            .await
            .unwrap();
        other
    }

    pub fn jar_file(&self) -> PathBuf {
        self.data
            .path()
            .join("cookies")
            .join(format!("{}.json", self.ws_id))
    }

    pub async fn plan(&self, id: Id, options: &LoadOptions) -> Result<LoadPlan, EngineError> {
        self.engine.load_plan(RunTarget::Item(id), options).await
    }

    pub async fn load(&self, id: Id, options: LoadOptions) -> Ran {
        run_load(&self.engine, &self.server, id, options, None).await
    }

    pub async fn load_stop(&self, id: Id, options: LoadOptions, stop: Stop) -> Ran {
        run_load(&self.engine, &self.server, id, options, Some(stop)).await
    }

    /// The report of a load that must succeed.
    pub async fn report(&self, id: Id, options: LoadOptions) -> LoadReport {
        let ran = self.load(id, options).await;
        ran.result.expect("load_test failed")
    }
}

/// Runs `load_test` of `id` on `engine` with a live receiver; cancels on `stop`.
pub async fn run_load(
    engine: &Engine,
    server: &Server,
    id: Id,
    options: LoadOptions,
    stop: Option<Stop>,
) -> Ran {
    let (tx, mut rx) = mpsc::channel(4096);
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let load = async {
        let r = engine
            .load_test(RunTarget::Item(id), options, tx, cancel.clone())
            .await;
        (r, Instant::now())
    };
    let watch = async {
        let mut events = vec![];
        while let Some(e) = rx.recv().await {
            events.push(e);
        }
        events
    };
    let stopper = async {
        match stop? {
            Stop::Arrival(path) => {
                while server.count_path(path) == 0 {
                    assert!(started.elapsed() < Duration::from_secs(30), "no {path}");
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            Stop::After(d) => {
                tokio::time::sleep_until(tokio::time::Instant::from_std(started + d)).await
            }
        }
        cancel.cancel();
        Some(Instant::now())
    };
    let ((result, done_at), events, cancelled_at) = tokio::join!(load, watch, stopper);
    Ran {
        result,
        events,
        after_cancel: cancelled_at.map(|c| done_at.saturating_duration_since(c)),
    }
}

pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

// ---------------------------------------------------------------- options

pub fn config(vus: u32, rps: Option<u32>, duration_ms: u64) -> LoadConfig {
    LoadConfig {
        vus,
        rps,
        duration_ms,
        ramp_up_ms: 0,
        no_limits: false,
    }
}

pub fn options(config: LoadConfig) -> LoadOptions {
    LoadOptions {
        config,
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: SendContext::default(),
    }
}

pub fn options_ctx(config: LoadConfig, context: SendContext) -> LoadOptions {
    LoadOptions {
        context,
        ..options(config)
    }
}

/// Options of a valid one-second load at `rps` 2.
pub fn short() -> LoadOptions {
    options(config(1, Some(2), 1_000))
}

// ---------------------------------------------------------------- events and errors

pub fn ticks(events: &[LoadEvent]) -> Vec<LoadBucket> {
    events
        .iter()
        .filter_map(|e| match e {
            LoadEvent::Tick(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

/// `started` / `tick` / `completed` of each event.
pub fn kinds(events: &[LoadEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|e| match e {
            LoadEvent::Started { .. } => "started",
            LoadEvent::Tick(_) => "tick",
            LoadEvent::Completed { .. } => "completed",
        })
        .collect()
}

/// Warning codes of a list, in order.
pub fn warning_codes(list: &[sendrook_model::Diagnostic]) -> Vec<String> {
    list.iter().map(|d| d.code.clone()).collect()
}

/// `(code, args)` of an engine error.
pub fn code_args(e: &EngineError) -> (String, Vec<(String, String)>) {
    (e.code().to_string(), e.args().into_iter().collect())
}

/// Asserts `r` is `Err` with `code` and exactly `args`.
#[track_caller]
pub fn assert_err<T: std::fmt::Debug>(
    r: &Result<T, EngineError>,
    code: &str,
    args: &[(&str, &str)],
) {
    let e = r.as_ref().expect_err("expected an error");
    let want: Vec<(String, String)> = args
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(code_args(e), (code.to_string(), want), "{e:?}");
}
