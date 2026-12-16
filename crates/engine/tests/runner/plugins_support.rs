//! Shared fixtures of the plugin tests (Fixture chung of M11B): machine `M` (settings,
//! plugin store and a recording trash bin in a temp folder, plugin calls limited to
//! 200 ms), servers `S`/`S2` recording every request, workspace `W` (`Shop` with
//! `Get me`, `Fn` and `Plain`, environment `Dev`, cookie `sid=c1`) and the standard
//! install-and-approve step.
// Helpers shared by several test modules; not each module uses each one.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineShared, PluginLimits, SharedOptions, TrashBin,
};
use sendrook_model::{
    Auth, BearerAuth, CookieRow, EnvironmentSelection, Id, KeyValue, NewItem, ParentRef,
    PluginAuth, PluginGrants, PluginInfo, RequestEdit, SecretScope, SendContext, Variable,
    WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::plugin_wasm;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::templates_support::RecordingBin;

/// How long a test waits for an expected event.
pub const RECV: Duration = Duration::from_secs(5);
/// The window in which "no event" is checked.
pub const QUIET: Duration = Duration::from_millis(2_500);

/// Machine M: settings at `<tmp>/cfg/settings.json` (plugin store
/// `<tmp>/cfg/plugins/`), files to install in `<tmp>/in/`, removed files in
/// `<tmp>/trash/`, plugin calls limited to 200 ms and 64 MiB.
pub struct M {
    pub tmp: TempDir,
    pub base: PathBuf,
    pub options: SharedOptions,
    pub bin: Arc<RecordingBin>,
    pub engine: Engine,
}

impl M {
    pub fn new() -> M {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        for dir in ["cfg", "in", "trash"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
            plugin_limits: PluginLimits {
                timeout_ms: 200,
                memory_bytes: 67_108_864,
            },
            ..SharedOptions::default()
        };
        let bin = Arc::new(RecordingBin {
            dir: base.join("trash"),
            got: Mutex::default(),
        });
        let engine = engine(&options, &bin);
        M {
            tmp,
            base,
            options,
            bin,
            engine,
        }
    }

    /// The plugin store folder.
    pub fn store(&self) -> PathBuf {
        self.base.join("cfg/plugins")
    }

    /// A new engine over the same options and bin, as after a restart of the app.
    pub fn restart(&self) -> Engine {
        engine(&self.options, &self.bin)
    }

    /// Writes fixture `name` (with `vars`) as `<tmp>/in/<file>.wasm`; returns its path.
    pub fn wasm(&self, name: &str, file: &str, vars: &[(&str, &str)]) -> PathBuf {
        let path = self.base.join("in").join(format!("{file}.wasm"));
        fs::write(&path, plugin_wasm(name, vars)).unwrap();
        path
    }

    /// Writes `<tmp>/in/<dir>/{plugin.json, plugin.wasm}` (`manifest` as given, the
    /// module = fixture `name` with `vars`); returns the folder.
    pub fn folder(
        &self,
        dir: &str,
        manifest: &Value,
        name: &str,
        vars: &[(&str, &str)],
    ) -> PathBuf {
        let path = self.base.join("in").join(dir);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("plugin.json"), manifest.to_string()).unwrap();
        fs::write(path.join("plugin.wasm"), plugin_wasm(name, vars)).unwrap();
        path
    }

    /// "Install and approve X": installs `<tmp>/in/<file>.wasm` of fixture `name` and
    /// grants everything.
    pub async fn install(&self, name: &str, file: &str, vars: &[(&str, &str)]) -> PluginInfo {
        let path = self.wasm(name, file, vars);
        let info = self.engine.plugin_install(path, false).await.unwrap();
        self.engine
            .plugin_approve(&info.manifest.id, ALL)
            .await
            .unwrap()
    }
}

/// Every grant.
pub const ALL: PluginGrants = PluginGrants {
    network: true,
    variables: true,
    secrets: true,
};

fn engine(options: &SharedOptions, bin: &Arc<RecordingBin>) -> Engine {
    Engine::with_shared(EngineShared::new(options.clone()).unwrap())
        .with_trash(Arc::clone(bin) as Arc<dyn TrashBin>)
}

// ---------------------------------------------------------------- servers

/// One request a server received.
#[derive(Debug, Clone)]
pub struct Got {
    pub method: String,
    pub path: String,
    /// Raw query string, `""` without one.
    pub query: String,
    /// Lowercase names; repeated headers joined with `", "`.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Got {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

type Log = Arc<Mutex<Vec<Got>>>;

/// A hyper server on `127.0.0.1:<port>` recording every request.
pub struct Server {
    /// `http://127.0.0.1:<port>`.
    pub base: String,
    pub log: Log,
}

impl Server {
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub fn got(&self) -> Vec<Got> {
        self.log.lock().unwrap().clone()
    }
}

/// Server S: `/echo` (the request as JSON `{method, path, query, headers}`;
/// `?set=1` adds `Set-Cookie: p=1; Path=/`), `/token` (`tok-1`), `/slow` (`ok` after
/// 400 ms), `/redirect` (302 to `/echo` of S2), `/big` (9 MiB of `a`).
/// Returns S and S2 (which answers `/echo` alike).
pub async fn servers() -> (Server, Server) {
    let s2 = serve(None).await;
    let s = serve(Some(s2.url("/echo"))).await;
    (s, s2)
}

async fn serve(redirect: Option<String>) -> Server {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let hits = log.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (hits, redirect) = (hits.clone(), redirect.clone());
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| {
                    answer(req, hits.clone(), redirect.clone())
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                    .await;
            });
        }
    });
    Server { base, log }
}

async fn answer(
    req: hyper::Request<hyper::body::Incoming>,
    log: Log,
    redirect: Option<String>,
) -> Result<hyper::Response<String>, Infallible> {
    use hyper::body::Body as _;
    let (parts, body) = req.into_parts();
    let mut body = std::pin::pin!(body);
    let mut bytes = Vec::new();
    while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
        if let Ok(data) = frame.unwrap().into_data() {
            bytes.extend_from_slice(&data);
        }
    }
    let mut headers = BTreeMap::<String, String>::new();
    for (k, v) in &parts.headers {
        let v = v.to_str().unwrap_or_default();
        headers
            .entry(k.to_string())
            .and_modify(|old| {
                old.push_str(", ");
                old.push_str(v);
            })
            .or_insert_with(|| v.to_owned());
    }
    let got = Got {
        method: parts.method.to_string(),
        path: parts.uri.path().to_owned(),
        query: parts.uri.query().unwrap_or_default().to_owned(),
        headers,
        body: bytes,
    };
    log.lock().unwrap().push(got.clone());
    let ok = hyper::Response::builder().status(200);
    let response = match got.path.as_str() {
        "/echo" => {
            let echo = json!({
                "method": got.method,
                "path": got.path,
                "query": got.query,
                "headers": got.headers,
            });
            let ok = ok.header("content-type", "application/json");
            let ok = if got.query.split('&').any(|p| p == "set=1") {
                ok.header("set-cookie", "p=1; Path=/")
            } else {
                ok
            };
            ok.body(echo.to_string())
        }
        "/token" => ok.body("tok-1".to_owned()),
        "/slow" => {
            tokio::time::sleep(Duration::from_millis(400)).await;
            ok.body("ok".to_owned())
        }
        "/redirect" if redirect.is_some() => hyper::Response::builder()
            .status(302)
            .header("location", redirect.unwrap_or_default())
            .body(String::new()),
        "/big" => ok.body("a".repeat(9 * 1024 * 1024)),
        _ => hyper::Response::builder().status(404).body(String::new()),
    };
    Ok(response.unwrap())
}

// ---------------------------------------------------------------- workspace

/// Workspace W at `<tmp>/w` on machine M, open in `m.engine`, environment `Dev`
/// selected; servers S and S2 running.
pub struct W {
    pub m: M,
    pub s: Server,
    pub s2: Server,
    pub root: PathBuf,
    pub shop: Id,
    pub dev: Id,
    pub get_me: Id,
    pub fn_req: Id,
    pub plain: Id,
}

impl W {
    /// The request file of `Get me`.
    pub const GET_ME_FILE: &'static str = "collections/shop/get-me.req.yaml";

    pub fn engine(&self) -> &Engine {
        &self.m.engine
    }

    /// "Send R": `execute` with environment `Dev`.
    pub async fn send(&self, id: Id) -> sendrook_engine::ExecutionResult {
        self.engine()
            .execute(id, self.ctx(), CancellationToken::new())
            .await
            .unwrap()
    }

    /// The send context of the fixture: environment `Dev`.
    pub fn ctx(&self) -> SendContext {
        SendContext {
            environment: EnvironmentSelection::Id(self.dev),
            ..SendContext::default()
        }
    }
}

async fn request(engine: &Engine, shop: Id, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = engine
        .create_item(ParentRef::Collection(shop), NewItem::Request, name, None)
        .await
        .unwrap();
    for e in edits {
        engine.edit_request(id, e).await.unwrap();
    }
    engine.save_request(id).await.unwrap();
    id
}

/// The auth of `Get me`.
pub fn get_me_auth() -> Auth {
    Auth::Plugin(PluginAuth {
        plugin: "auth-const".into(),
        auth_type: "token".into(),
        fields: BTreeMap::from([
            ("user".into(), "{{user}}".into()),
            ("key".into(), "k-secret-1".into()),
        ]),
        extra: Default::default(),
    })
}

/// Builds workspace W on a new machine M with servers S and S2.
pub async fn workspace_w() -> W {
    let m = M::new();
    let (s, s2) = servers().await;
    let root = m.base.join("w");
    let engine = &m.engine;
    engine
        .create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let config = engine.item_config(shop).await.unwrap();
    let bearer = Auth::Bearer(BearerAuth {
        token: "{{user}}".into(),
        prefix: None,
        extra: Default::default(),
    });
    engine
        .set_item_config(shop, vec![], vec![], bearer, config.revision)
        .await
        .unwrap();
    let get_me = request(
        engine,
        shop,
        "Get me",
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url(s.url("/echo")),
            RequestEdit::Headers(vec![KeyValue::new("Accept", "application/json")]),
            RequestEdit::Auth(get_me_auth()),
        ],
    )
    .await;
    let fn_req = request(
        engine,
        shop,
        "Fn",
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url(s.url("/echo?a={{$faker.name}}&b={{$faker.name}}")),
            RequestEdit::Auth(Auth::None),
        ],
    )
    .await;
    let plain = request(
        engine,
        shop,
        "Plain",
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url(s.url("/echo")),
            RequestEdit::Auth(Auth::Inherit),
        ],
    )
    .await;
    assert!(root.join(W::GET_ME_FILE).is_file());
    let revision = engine.environments().await.unwrap().revision;
    let snap = engine
        .create_environment("Dev".into(), revision)
        .await
        .unwrap();
    let mut dev = (snap.environments.into_iter())
        .find(|e| e.name == "Dev")
        .unwrap();
    let dev_id = dev.id;
    dev.variables = vec![
        variable("user", "ada", false),
        variable("api_secret", "", true),
    ];
    engine.save_environment(dev, snap.revision).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: dev_id },
            "api_secret".into(),
            "s3cret".into(),
        )
        .await
        .unwrap();
    engine.select_environment(Some(dev_id)).await.unwrap();
    let jar = engine.cookies_list().await.unwrap().revision;
    engine
        .cookie_set(
            CookieRow {
                domain: "127.0.0.1".into(),
                path: "/".into(),
                name: "sid".into(),
                value: "c1".into(),
                expires: None,
                secure: false,
                http_only: false,
                same_site: None,
                host_only: true,
                persistent: false,
            },
            jar,
        )
        .await
        .unwrap();
    W {
        m,
        s,
        s2,
        root,
        shop,
        dev: dev_id,
        get_me,
        fn_req,
        plain,
    }
}

fn variable(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Default::default(),
    }
}
