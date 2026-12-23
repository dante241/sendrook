//! Fixture chung of the plugin suite: machine `M` (settings, plugin store, history and a
//! recording trash bin in a temp folder; plugin calls limited to 200 ms and 64 MiB; a
//! secret store that records writes), servers `S`/`S2` recording every request,
//! workspace `W` (`Shop` with Bearer `{{user}}`; `Get me`, `Fn`, `Plain`; environment
//! `Dev` with `user = ada` and secret `api_secret = s3cret`; cookie `sid=c1`), the
//! standard "install + approve" step, plugin folders ("new versions"), and readers that
//! turn console entries and history into JSON.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::plugins::embedded_manifest;
use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, ExecutionResult, PluginLimits,
    SharedOptions, TrashBin,
};
use sendrook_model::{
    Auth, BearerAuth, ConsoleEntry, ConsoleFilter, CookieRow, Diagnostic, EnvironmentSelection,
    HistoryEntry, HistoryQuery, Id, KeyValue, NewItem, ParentRef, PluginAuth, PluginCatalog,
    PluginGrants, PluginInfo, RequestEdit, SecretScope, SendContext, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretError, SecretStore};
use sendrook_test_support::plugin_wasm;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Upper bound of every awaited event.
pub const RECV: Duration = Duration::from_secs(5);
/// Window in which "no event" is checked.
pub const QUIET: Duration = Duration::from_millis(2_500);

/// Every grant.
pub const ALL: PluginGrants = PluginGrants {
    network: true,
    variables: true,
    secrets: true,
};

/// No grant.
pub const NONE: PluginGrants = PluginGrants {
    network: false,
    variables: false,
    secrets: false,
};

pub fn grants(network: bool, variables: bool, secrets: bool) -> PluginGrants {
    PluginGrants {
        network,
        variables,
        secrets,
    }
}

// ---------------------------------------------------------------- codes

/// `(code, args)` of an engine error.
pub fn coded_err(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_owned(), e.args())
}

/// `(code, args)` of the error of `r`; panics on success.
pub fn fail<T: std::fmt::Debug>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("unexpectedly succeeded with {v:?}"),
        Err(e) => coded_err(&e),
    }
}

/// The value of `r`; panics with the code and args of an error.
pub fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()))
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// `(code, args)` of every diagnostic.
pub fn coded(diags: &[Diagnostic]) -> Vec<(String, BTreeMap<String, String>)> {
    diags
        .iter()
        .map(|d| (d.code.clone(), d.args.clone()))
        .collect()
}

/// Whether `diags` holds `code` with exactly `pairs`.
pub fn has(diags: &[Diagnostic], code: &str, pairs: &[(&str, &str)]) -> bool {
    diags
        .iter()
        .any(|d| d.code == code && d.args == args(pairs))
}

/// Diagnostics of `diags` with `code`.
pub fn with_code<'a>(diags: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    diags.iter().filter(|d| d.code == code).collect()
}

// ---------------------------------------------------------------- machine M

/// A trash bin moving every path into `<tmp>/trash/` and recording the paths.
pub struct RecordingBin {
    pub dir: PathBuf,
    pub got: Mutex<Vec<PathBuf>>,
}

impl RecordingBin {
    pub fn paths(&self) -> Vec<PathBuf> {
        self.got.lock().unwrap().clone()
    }
}

impl TrashBin for RecordingBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            let mut got = self.got.lock().unwrap();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(p, self.dir.join(format!("{}-{name}", got.len())))?;
            got.push(p.clone());
        }
        Ok(())
    }
}

/// An in-memory secret store recording the key of every write (`set`, `delete`).
#[derive(Default)]
pub struct RecordingStore {
    inner: MemoryStore,
    pub writes: Mutex<Vec<String>>,
}

impl RecordingStore {
    pub fn writes(&self) -> usize {
        self.writes.lock().unwrap().len()
    }
}

impl SecretStore for RecordingStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.inner.get(key)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.writes.lock().unwrap().push(key.to_owned());
        self.inner.set(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.writes.lock().unwrap().push(key.to_owned());
        self.inner.delete(key)
    }
}

/// Machine M: settings at `<tmp>/cfg/settings.json` (plugin store
/// `<tmp>/cfg/plugins/`), history under `<tmp>/data/`, files to install in `<tmp>/in/`,
/// removed files in `<tmp>/trash/`.
pub struct M {
    pub tmp: TempDir,
    pub base: PathBuf,
    pub options: SharedOptions,
    pub bin: Arc<RecordingBin>,
    pub secrets: Arc<RecordingStore>,
    pub engine: Engine,
}

impl M {
    /// Plugin calls limited to 200 ms and 64 MiB.
    pub fn new() -> M {
        M::with_limits(PluginLimits {
            timeout_ms: 200,
            memory_bytes: 67_108_864,
        })
    }

    pub fn with_limits(limits: PluginLimits) -> M {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "in", "trash", "data"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let secrets = Arc::new(RecordingStore::default());
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                Arc::clone(&secrets) as Arc<dyn SecretStore>
            )),
            plugin_limits: limits,
            ..SharedOptions::new(sendrook_test_support::memory_stores())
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
            secrets,
            engine,
        }
    }

    /// The plugin store folder `<tmp>/cfg/plugins`.
    pub fn store(&self) -> PathBuf {
        self.base.join("cfg/plugins")
    }

    /// `<tmp>/cfg/settings.json`.
    pub fn settings_file(&self) -> PathBuf {
        self.base.join("cfg/settings.json")
    }

    /// `settings.json` as JSON (`{}` when not written yet).
    pub fn settings_json(&self) -> Value {
        match fs::read(self.settings_file()) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap(),
            Err(_) => json!({}),
        }
    }

    /// The `plugins` row of `settings.json` for `id`.
    pub fn settings_row(&self, id: &str) -> Option<Value> {
        self.settings_json()["plugins"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["id"] == id).cloned())
    }

    /// Every file of the plugin store and `settings.json`, with bytes.
    pub fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = tree(&self.store());
        if let Ok(bytes) = fs::read(self.settings_file()) {
            out.insert(self.settings_file(), bytes);
        }
        out
    }

    /// A new engine over the same options and bin, as after a restart of the app.
    pub fn restart(&self) -> Engine {
        engine(&self.options, &self.bin)
    }

    /// Writes fixture `name` (with `vars`) as `<tmp>/in/<file>.wasm`; returns its path.
    pub fn wasm(&self, name: &str, file: &str, vars: &[(&str, &str)]) -> PathBuf {
        self.input(&format!("{file}.wasm"), plugin_wasm(name, vars))
    }

    /// Writes `bytes` as `<tmp>/in/<name>`; returns its path.
    pub fn input(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.base.join("in").join(name);
        fs::write(&path, bytes).unwrap();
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

    /// "Install X": installs `<tmp>/in/<file>.wasm` of fixture `name` (status `new`).
    pub async fn install_new(&self, name: &str, file: &str, vars: &[(&str, &str)]) -> PluginInfo {
        let path = self.wasm(name, file, vars);
        must(self.engine.plugin_install(path, false).await)
    }

    /// "Install + approve X": installs and grants everything.
    pub async fn install(&self, name: &str, file: &str, vars: &[(&str, &str)]) -> PluginInfo {
        self.install_with(name, file, vars, ALL).await
    }

    /// Installs and approves with `grants`.
    pub async fn install_with(
        &self,
        name: &str,
        file: &str,
        vars: &[(&str, &str)],
        grants: PluginGrants,
    ) -> PluginInfo {
        let info = self.install_new(name, file, vars).await;
        must(self.engine.plugin_approve(&info.manifest.id, grants).await)
    }

    /// Installs `bytes` written as `<tmp>/in/<file>.wasm` and grants everything.
    pub async fn install_bytes(&self, file: &str, bytes: Vec<u8>) -> PluginInfo {
        let path = self.input(&format!("{file}.wasm"), bytes);
        let info = must(self.engine.plugin_install(path, false).await);
        must(self.engine.plugin_approve(&info.manifest.id, ALL).await)
    }

    /// The catalog of `self.engine`.
    pub async fn catalog(&self) -> PluginCatalog {
        must(self.engine.plugins().await)
    }
}

impl Default for M {
    fn default() -> Self {
        M::new()
    }
}

fn engine(options: &SharedOptions, bin: &Arc<RecordingBin>) -> Engine {
    Engine::with_shared(EngineShared::new(options.clone()).unwrap())
        .with_trash(Arc::clone(bin) as Arc<dyn TrashBin>)
}

/// An engine with no settings file (no plugin store), default plugin limits.
pub fn storeless() -> Engine {
    let options = SharedOptions {
        settings_path: None,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
}

/// Every file under `dir` (recursively) with its bytes; empty when `dir` is missing.
pub fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = fs::read(&p).unwrap();
                out.insert(p, bytes);
            }
        }
    }
    out
}

/// Sorted entry names of `dir` (empty when it does not exist).
pub fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The manifest embedded in fixture `name` (with `vars`) as JSON.
pub fn manifest_of(name: &str, vars: &[(&str, &str)]) -> Value {
    let bytes = embedded_manifest(&plugin_wasm(name, vars))
        .unwrap()
        .unwrap_or_else(|| panic!("fixture {name} has no manifest"));
    serde_json::from_slice(&bytes).unwrap()
}

/// `bytes` as WAT string content.
pub fn wat_str(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// A module of plugin `id` (auth type `t`, no field, no permission) whose `sr_auth`
/// returns `output` verbatim.
pub fn const_auth_wasm(id: &str, output: &str) -> Vec<u8> {
    let manifest = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": id,
        "name": id,
        "version": "1.0.0",
        "provides": {"auth": [{"type": "t", "label": "T"}]},
        "permissions": {},
    });
    let packed = (1024u64 << 32) | output.len() as u64;
    let text = format!(
        r#"(module
  (@custom "sendrook-plugin" "{manifest}")
  (memory (export "memory") 1)
  (global $next (mut i32) (i32.const 8192))
  (func (export "sr_alloc") (param $n i32) (result i32) (local $p i32)
    global.get $next
    local.set $p
    global.get $next
    local.get $n
    i32.add
    global.set $next
    local.get $p)
  (func (export "sr_auth") (param i32 i32) (result i64)
    i64.const {packed})
  (data (i32.const 1024) "{output}"))"#,
        manifest = wat_str(manifest.to_string().as_bytes()),
        output = wat_str(output.as_bytes()),
    );
    wat::parse_str(text).unwrap()
}

/// The `__URL__` most auth-http tests need.
pub fn url_var(url: &str) -> [(&'static str, String); 1] {
    [("__URL__", url.to_owned())]
}

/// `vars` borrowed as the fixture wants them.
pub fn vars<'a>(owned: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    owned.iter().map(|(k, v)| (*k, v.as_str())).collect()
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
    /// Names in the order received (lowercase).
    pub order: Vec<String>,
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
    pub port: u16,
    pub log: Log,
}

impl Server {
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub fn got(&self) -> Vec<Got> {
        self.log.lock().unwrap().clone()
    }

    /// Requests received on `path` with query `query`.
    pub fn got_at(&self, path: &str, query: &str) -> Vec<Got> {
        (self.got().into_iter())
            .filter(|g| g.path == path && g.query == query)
            .collect()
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
    let port = listener.local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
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
    Server { base, port, log }
}

async fn answer(
    req: hyper::Request<hyper::body::Incoming>,
    log: Log,
    redirect: Option<String>,
) -> Result<hyper::Response<String>, Infallible> {
    use hyper::body::Body as _;
    let (parts, body) = req.into_parts();
    let mut body = std::pin::pin!(body);
    while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
        let _ = frame;
    }
    let mut headers = BTreeMap::<String, String>::new();
    let mut order = Vec::new();
    for (k, v) in &parts.headers {
        let v = v.to_str().unwrap_or_default();
        order.push(k.to_string());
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
        order,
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

/// `%7B`/`%7D`/`%24` (any case) decoded: a query as typed.
pub fn unbrace(query: &str) -> String {
    query
        .replace("%7B", "{")
        .replace("%7b", "{")
        .replace("%7D", "}")
        .replace("%7d", "}")
        .replace("%24", "$")
}

// ---------------------------------------------------------------- workspace W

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

    /// The send context of the fixture: environment `Dev`.
    pub fn ctx(&self) -> SendContext {
        SendContext {
            environment: EnvironmentSelection::Id(self.dev),
            ..SendContext::default()
        }
    }

    /// "Send R" as a result.
    pub async fn try_send(&self, id: Id) -> Result<ExecutionResult, EngineError> {
        self.engine()
            .execute(id, self.ctx(), CancellationToken::new())
            .await
    }

    /// "Send R"; panics on an error.
    pub async fn send(&self, id: Id) -> ExecutionResult {
        must(self.try_send(id).await)
    }

    /// "Send R"; the parts of `Completed`.
    pub async fn completed(&self, id: Id) -> Sent {
        Sent::of(self.send(id).await)
    }

    /// Edits request `id` and saves it.
    pub async fn edit(&self, id: Id, edits: Vec<RequestEdit>) {
        for e in edits {
            must(self.engine().edit_request(id, e).await);
        }
        must(self.engine().save_request(id).await);
    }

    /// Sets the auth of `Get me` to plugin `plugin` / `auth_type` with `fields`.
    pub async fn get_me_auth(&self, plugin: &str, auth_type: &str, fields: &[(&str, &str)]) {
        let auth = Auth::Plugin(PluginAuth {
            plugin: plugin.into(),
            auth_type: auth_type.into(),
            fields: args(fields),
            extra: Default::default(),
        });
        self.edit(self.get_me, vec![RequestEdit::Auth(auth)]).await;
    }

    /// A new request `name` in `Shop` with `edits`.
    pub async fn add_request(&self, name: &str, edits: Vec<RequestEdit>) -> Id {
        request(self.engine(), self.shop, name, edits).await
    }

    /// Restarts the app: a new engine over the same options, W opened again.
    pub async fn restart(&mut self) {
        self.m.engine = self.m.restart();
        must(self.m.engine.open_workspace(&self.root).await);
    }

    /// Sets the value of secret `api_secret` of `Dev`.
    pub async fn set_api_secret(&self, value: &str) {
        must(
            self.engine()
                .secret_set(
                    SecretScope::Environment { id: self.dev },
                    "api_secret".into(),
                    value.into(),
                )
                .await,
        );
    }

    /// Every file under W with its bytes.
    pub fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        tree(&self.root)
    }

    pub fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }
}

/// The parts of `ExecutionResult::Completed`.
pub struct Sent {
    pub sent: sendrook_model::SentRequest,
    pub warnings: Vec<Diagnostic>,
    pub script_logs: Vec<sendrook_model::ConsoleScriptLog>,
}

impl Sent {
    pub fn of(r: ExecutionResult) -> Sent {
        match r {
            ExecutionResult::Completed {
                sent,
                warnings,
                script_logs,
                ..
            } => Sent {
                sent,
                warnings,
                script_logs,
            },
            ExecutionResult::Cancelled => panic!("send was cancelled"),
        }
    }

    /// Texts of the script logs.
    pub fn logs(&self) -> Vec<String> {
        self.script_logs.iter().map(|l| l.text.clone()).collect()
    }

    /// Texts of the logs of plugin `id` with the `<id>: ` prefix removed.
    pub fn plugin_logs(&self, id: &str) -> Vec<String> {
        let prefix = format!("{id}: ");
        (self.script_logs.iter())
            .filter_map(|l| l.text.strip_prefix(&prefix).map(str::to_owned))
            .collect()
    }
}

async fn request(engine: &Engine, shop: Id, name: &str, edits: Vec<RequestEdit>) -> Id {
    let (id, _) = must(
        engine
            .create_item(ParentRef::Collection(shop), NewItem::Request, name, None)
            .await,
    );
    for e in edits {
        must(engine.edit_request(id, e).await);
    }
    must(engine.save_request(id).await);
    id
}

/// The auth of `Get me`.
pub fn get_me_auth() -> Auth {
    Auth::Plugin(PluginAuth {
        plugin: "auth-const".into(),
        auth_type: "token".into(),
        fields: args(&[("user", "{{user}}"), ("key", "k-secret-1")]),
        extra: Default::default(),
    })
}

/// Builds workspace W on a new machine M with servers S and S2.
pub async fn workspace_w() -> W {
    workspace_w_on(M::new()).await
}

/// Builds workspace W on machine `m` with servers S and S2.
pub async fn workspace_w_on(m: M) -> W {
    let (s, s2) = servers().await;
    let root = m.base.join("w");
    let engine = &m.engine;
    must(
        engine
            .create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
            .await,
    );
    let (shop, _) = must(
        engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
            .await,
    );
    let config = must(engine.item_config(shop).await);
    let bearer = Auth::Bearer(BearerAuth {
        token: "{{user}}".into(),
        prefix: None,
        extra: Default::default(),
    });
    must(
        engine
            .set_item_config(shop, vec![], vec![], bearer, config.revision)
            .await,
    );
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
    let revision = must(engine.environments().await).revision;
    let snap = must(engine.create_environment("Dev".into(), revision).await);
    let mut dev = (snap.environments.into_iter())
        .find(|e| e.name == "Dev")
        .unwrap();
    let dev_id = dev.id;
    dev.variables = vec![
        variable("user", "ada", false),
        variable("api_secret", "", true),
    ];
    must(engine.save_environment(dev, snap.revision).await);
    must(
        engine
            .secret_set(
                SecretScope::Environment { id: dev_id },
                "api_secret".into(),
                "s3cret".into(),
            )
            .await,
    );
    must(engine.select_environment(Some(dev_id)).await);
    let jar = must(engine.cookies_list().await).revision;
    must(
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
            .await,
    );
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

// ---------------------------------------------------------------- console, history

/// Every console entry of `engine`, oldest first as listed.
pub fn console(engine: &Engine) -> Vec<ConsoleEntry> {
    (engine.console_list(ConsoleFilter::default()).entries.iter())
        .map(|s| must(engine.console_get(s.id)))
        .collect()
}

/// "The entry of send R": request `id`, name `name`.
pub fn entry(engine: &Engine, id: Id, name: &str) -> ConsoleEntry {
    let all = console(engine);
    (all.iter())
        .rev()
        .find(|e| e.request_id == id && e.request_name == name)
        .cloned()
        .unwrap_or_else(|| {
            let seen: Vec<&str> = all.iter().map(|e| e.request_name.as_str()).collect();
            panic!("no console entry {name} among {seen:?}")
        })
}

/// History entries of request `id`, newest first.
pub async fn history(engine: &Engine, id: Id) -> Vec<HistoryEntry> {
    engine.history_idle().await;
    let page = must(
        engine
            .history_list(HistoryQuery {
                text: None,
                request_id: Some(id),
                before: None,
                limit: 0,
            })
            .await,
    );
    let mut out = Vec::new();
    for s in page.entries {
        out.push(must(engine.history_get(s.id).await));
    }
    out
}

/// Number of history entries of every request.
pub async fn history_count(engine: &Engine) -> usize {
    engine.history_idle().await;
    must(
        engine
            .history_list(HistoryQuery {
                text: None,
                request_id: None,
                before: None,
                limit: 0,
            })
            .await,
    )
    .entries
    .len()
}

/// `serde_json::to_string` of a console entry.
pub fn entry_json(e: &ConsoleEntry) -> String {
    serde_json::to_string(e).unwrap()
}

/// `serde_json::to_string` of a history entry.
pub fn history_json(e: &HistoryEntry) -> String {
    serde_json::to_string(e).unwrap()
}

/// The value of header `name` (case-insensitive) in a sent request.
pub fn sent_header<'a>(sent: &'a sendrook_model::SentRequest, name: &str) -> Option<&'a str> {
    (sent.headers.iter())
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}
