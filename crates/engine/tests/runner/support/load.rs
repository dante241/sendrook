//! Fixtures of the load tests: a local server and the `load-api` workspace that targets it.
//! Server: `GET /ok` 200, `GET /status/<n>` `<n>`, `GET /slow` 200 after 1.2 s, `GET /login`
//! 200 + `Set-Cookie: sid=<k>; Path=/` (`k` = 1, 2, … per `/login`), `GET /me` body = the
//! `Cookie` header it got, `GET /echo` body = JSON of the headers it got, `POST /token`
//! an OAuth 2.0 token reply.
//! `load-api` (trusted, `Local` selected, data dir on): env `Local` (`baseUrl` = server,
//! `envVal = e1`, secret `token = s3cret`, prompt `order_id`), env `Remote` (`baseUrl =
//! http://sendrook-remote.invalid`); collection `Load` → `Ok`, `Slow`, `Echo`, `Key`, `Err500`,
//! `Assert404`, `Scripted`, `Prompted`, `Strict`, folder `Session` → `Me`, `Login`;
//! collection `More` → `OAuth` (client credentials, token URL on the server), `RemoteDep`
//! (remote host, pre-request script), `Chained` (local, refs `RemoteDep`), `SecretHost`
//! (host = secret `remoteHost` of `Local`, unset), empty folder `Empty`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::data_scope as m3;
use super::run::LockedStore;
use super::shop::copy_tree;
use m3::{Hit, Reply, SECRET, Server, at, bearer, pre, save_workspace, scripted, serve};
use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, MemoryStore, SecretStore, SharedOptions,
    mpsc,
};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, AuthPlacement, Diagnostic, Extra, Id, Item,
    LoadBucket, LoadConfig, LoadEvent, LoadOptions, LoadReport, LoadThresholds, OAuth2Auth,
    OAuth2ClientAuth, OAuth2Grant, SecretScope, SendContext, TrustDecision, Workspace,
};
use sendrook_script::Limits;
use tempfile::TempDir;

/// Host of the `Remote` environment.
pub const REMOTE_HOST: &str = "sendrook-remote.invalid";

fn route(hit: &Hit, logins: &AtomicU32) -> Reply {
    let path = hit.path();
    if let Some(n) = path.strip_prefix("/status/") {
        let n: u16 = n.parse().unwrap_or(400);
        return Reply::json(n, &format!(r#"{{"code":{n}}}"#));
    }
    match path {
        "/ok" => Reply::json(200, r#"{"ok":true}"#),
        "/token" => Reply::json(
            200,
            r#"{"access_token":"tok-1","token_type":"Bearer","expires_in":3600}"#,
        ),
        "/slow" => Reply::ok().delayed(Duration::from_millis(1200)),
        "/login" => {
            let k = logins.fetch_add(1, Ordering::SeqCst) + 1;
            Reply::ok().header("Set-Cookie", &format!("sid={k}; Path=/"))
        }
        "/me" => Reply::new(200, hit.header("cookie").unwrap_or_default()),
        "/echo" => {
            let headers: serde_json::Map<String, serde_json::Value> = (hit.headers.iter())
                .map(|(k, v)| (k.to_lowercase(), serde_json::Value::String(v.clone())))
                .collect();
            Reply::json(200, &serde_json::Value::Object(headers).to_string())
        }
        _ => Reply::new(404, ""),
    }
}

/// The `load-api` model for a server at `base`.
pub fn load_model(base: &str) -> Workspace {
    let get = |name: &str, path: &str| m3::request(name, "GET", &at(path));
    let mut echo = m3::with_headers(get("Echo", "/echo"), &[("X-Env", "{{envVal}}")]);
    echo.auth = bearer("{{token}}");
    let mut assert404 = get("Assert404", "/status/404");
    assert404.assertions = vec![Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }];
    let script = "pm.request.headers.add({key: 'X-Script', value: '1'})";
    let session = m3::folder(
        "Session",
        vec![
            Item::Request(get("Me", "/me")),
            Item::Request(get("Login", "/login")),
        ],
    );
    let mut items: Vec<Item> = [
        get("Ok", "/ok"),
        get("Slow", "/slow"),
        echo,
        get("Key", "/ok?api_key=abc123"),
        get("Err500", "/status/500"),
        assert404,
        scripted(get("Scripted", "/echo"), pre(script)),
        get("Prompted", "/ok?o={{order_id}}"),
        get("Strict", "/ok?x={{nope}}"),
    ]
    .into_iter()
    .map(Item::Request)
    .collect();
    items.push(Item::Folder(session));
    let local = m3::environment(
        "Local",
        vec![
            m3::var("baseUrl", base),
            m3::var("envVal", "e1"),
            m3::secret_var("token"),
            m3::var_prompt("order_id", ""),
        ],
    );
    let remote = m3::environment(
        "Remote",
        vec![m3::var("baseUrl", &format!("http://{REMOTE_HOST}"))],
    );
    let mut ws = m3::workspace(vec![m3::collection("Load", items), more_collection()]);
    ws.name = "load-api".into();
    ws.environments = vec![local, remote];
    ws.environments[0]
        .variables
        .push(m3::secret_var("remoteHost"));
    ws
}

/// Collection `More` of [`load_model`].
fn more_collection() -> sendrook_model::Collection {
    let get = |name: &str, url: &str| m3::request(name, "GET", url);
    let mut oauth = get("OAuth", &at("/ok"));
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
    let dep = get("RemoteDep", &format!("http://{REMOTE_HOST}/dep"));
    let items = vec![
        Item::Request(oauth),
        Item::Request(scripted(dep, pre("pm.variables.set('x', '1')"))),
        Item::Request(get(
            "Chained",
            &at("/ok?d={{response(\"RemoteDep\", \"missing\").status}}"),
        )),
        Item::Request(get("SecretHost", "http://{{remoteHost}}/ok")),
        Item::Folder(m3::folder("Empty", vec![])),
    ];
    m3::collection("More", items)
}

/// The open `load-api`: folder, data dir (settings, history, cookie jar), secret store,
/// server and engine.
pub struct LoadApi {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub engine: Engine,
    pub ws: Workspace,
}

/// `load-api`, trusted, `Local` selected, `token` = `s3cret`.
pub async fn load_api() -> LoadApi {
    let logins = AtomicU32::new(0);
    let server = serve(move |hit| route(hit, &logins));
    let ws = load_model(&server.base);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    let store = m3::store();
    let options = m3::team_options(&store, data.path(), Limits::default());
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let l = LoadApi {
        dir,
        data,
        store,
        server,
        engine,
        ws,
    };
    l.engine.open_workspace(l.dir.path()).await.unwrap();
    l.select_local().await;
    let scope = SecretScope::Environment { id: l.env("Local") };
    (l.engine.secret_set(scope, "token".into(), SECRET.into()))
        .await
        .unwrap();
    (l.engine.set_workspace_trust(TrustDecision::Trust))
        .await
        .unwrap();
    l
}

impl LoadApi {
    async fn select_local(&self) {
        let local = self.env("Local");
        self.engine.select_environment(Some(local)).await.unwrap();
    }

    /// A second engine on the same folder and data dir whose secret store is locked.
    pub async fn locked_engine(&self) -> Engine {
        let options = SharedOptions {
            secret_store: Some(Arc::new(LockedStore) as Arc<dyn SecretStore>),
            ..m3::team_options(&self.store, self.data.path(), Limits::default())
        };
        let engine = Engine::with_shared(EngineShared::new(options).unwrap());
        engine.open_workspace(self.dir.path()).await.unwrap();
        let local = self.env("Local");
        engine.select_environment(Some(local)).await.unwrap();
        engine
    }

    /// Opens a copy of the workspace in another folder (not trusted) on the same engine.
    pub async fn open_copy(&self) -> TempDir {
        let other = tempfile::tempdir().unwrap();
        let copy = other.path().join("load-api");
        copy_tree(self.dir.path(), &copy);
        self.engine.open_workspace(&copy).await.unwrap();
        self.select_local().await;
        other
    }

    pub fn env(&self, name: &str) -> Id {
        let env = self.ws.environments.iter().find(|e| e.name == name);
        env.unwrap_or_else(|| panic!("no environment {name}")).id
    }

    /// Id of the request or folder `name`, at any depth.
    pub fn id(&self, name: &str) -> Id {
        fn walk(items: &[Item], name: &str) -> Option<Id> {
            items.iter().find_map(|i| match i {
                Item::Request(r) => (r.name == name).then_some(r.id),
                Item::Folder(f) if f.name == name => Some(f.id),
                Item::Folder(f) => walk(&f.items, name),
            })
        }
        let found = self
            .ws
            .collections
            .iter()
            .find_map(|c| walk(&c.items, name));
        found.unwrap_or_else(|| panic!("no item {name}"))
    }

    /// The server's requests on `path`, in arrival order.
    pub fn hits(&self, path: &str) -> Vec<Hit> {
        m3::hits_on(&self.server, path)
    }

    /// Runs a load test of item `name` while `driver` reads its events; returns the result,
    /// the instant `load_test` returned, and what `driver` returned.
    pub async fn drive_with<T, F: Future<Output = T>>(
        &self,
        name: &str,
        options: LoadOptions,
        cancel: CancellationToken,
        driver: impl FnOnce(mpsc::Receiver<LoadEvent>) -> F,
    ) -> (Result<LoadReport, EngineError>, Instant, T) {
        let (tx, rx) = mpsc::channel(4096);
        let target = sendrook_model::RunTarget::Item(self.id(name));
        let run = async {
            let result = self.engine.load_test(target, options, tx, cancel).await;
            (result, Instant::now())
        };
        let ((result, returned), out) = tokio::join!(run, driver(rx));
        (result, returned, out)
    }

    /// Runs a load test of item `name`; returns the result and every event, in order.
    pub async fn drive(
        &self,
        name: &str,
        options: LoadOptions,
    ) -> (Result<LoadReport, EngineError>, Vec<LoadEvent>) {
        let collect = |mut rx: mpsc::Receiver<LoadEvent>| async move {
            let mut events = Vec::new();
            while let Some(e) = rx.recv().await {
                events.push(e);
            }
            events
        };
        let (result, _, events) =
            (self.drive_with(name, options, CancellationToken::new(), collect)).await;
        (result, events)
    }

    /// Runs a load test of item `name` and expects a report.
    pub async fn report(&self, name: &str, options: LoadOptions) -> LoadReport {
        self.drive(name, options).await.0.expect("load test failed")
    }

    /// Files under `<data dir>/cookies` with their bytes.
    pub fn jar_files(&self) -> BTreeMap<String, Vec<u8>> {
        let dir = self.data.path().join("cookies");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return BTreeMap::new();
        };
        let read = |p: &Path| std::fs::read(p).unwrap();
        (entries.map(|e| e.unwrap().path()))
            .map(|p| (p.display().to_string(), read(&p)))
            .collect()
    }
}

/// `LoadConfig` within the caps.
pub fn config(vus: u32, rps: Option<u32>, duration_ms: u64, ramp_up_ms: u64) -> LoadConfig {
    LoadConfig {
        vus,
        rps,
        duration_ms,
        ramp_up_ms,
        no_limits: false,
    }
}

/// Options of `config`, no thresholds, no folders, the default send context.
pub fn with_config(config: LoadConfig) -> LoadOptions {
    LoadOptions {
        config,
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: SendContext::default(),
    }
}

/// `vus` users at `rps` for `duration_ms`, no ramp-up.
pub fn opts(vus: u32, rps: Option<u32>, duration_ms: u64) -> LoadOptions {
    with_config(config(vus, rps, duration_ms, 0))
}

/// Codes of `warnings` equal to `code`, counted.
pub fn count(warnings: &[Diagnostic], code: &str) -> usize {
    warnings.iter().filter(|w| w.code == code).count()
}

/// The `Started` warnings of `events` (panics when there is no `Started`).
pub fn started_warnings(events: &[LoadEvent]) -> Vec<Diagnostic> {
    events
        .iter()
        .find_map(|e| match e {
            LoadEvent::Started { warnings, .. } => Some(warnings.clone()),
            _ => None,
        })
        .expect("no Started event")
}

/// The `Tick` buckets of `events`, in order.
pub fn ticks(events: &[LoadEvent]) -> Vec<LoadBucket> {
    events
        .iter()
        .filter_map(|e| match e {
            LoadEvent::Tick(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

/// `(name, value)` of every header of `hit` (names lower-cased), except `cookie`.
pub fn header_set(hit: &Hit) -> std::collections::BTreeSet<(String, String)> {
    (hit.headers.iter())
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "cookie")
        .collect()
}

/// The `sid` values of the `Cookie` header of `hit`.
pub fn sids(hit: &Hit) -> Vec<String> {
    let cookie = hit.header("cookie").unwrap_or_default();
    (cookie.split(';').map(str::trim))
        .filter_map(|p| p.strip_prefix("sid="))
        .map(str::to_owned)
        .collect()
}
