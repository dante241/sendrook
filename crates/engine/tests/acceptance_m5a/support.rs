//! Shared fixtures of the script suite: the local HTTP server of the "Fixture chung"
//! (`/echo`, `/login`, `/me`, `/plain`, `/status/404`, `/slow`, `/big`), the `team-api`
//! workspace (a `.git/` folder, environment `Development` with the secret `token`,
//! collection `Team API` with its scripts, the hand-written `Legacy` request, collection
//! `Static` → `Ping`), the Postman file `old.postman_collection.json`, and an engine over
//! an in-memory secret store, a temp settings file and a temp data dir (history).
//! Everything lives in temp directories removed on drop.

#![allow(dead_code)]

#[path = "../acceptance_m3b/common.rs"]
pub mod m3b;
pub use m3b::*;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, ExecutionResult, SharedOptions,
};
use sendrook_model::protocol_api::ProtocolRegistry;
use sendrook_model::{
    Body, ConsoleScriptLog, Diagnostic, Extra, Id, Item, LocalState, RawLang, Request, Response,
    Scripts, SecretScope, SendContext, SentRequest, TestResult, TrustDecision, UntrustedScripts,
    Workspace,
};
use sendrook_script::Limits;
use sendrook_storage::{MemoryStore, SecretStore};
use tempfile::TempDir;

// ---------------------------------------------------------------- server

pub const BIG_BYTES: usize = 9 * 1024 * 1024;

/// The fixture server: `POST /echo` answers `{"json", "args", "headers"}` (header names
/// lower-cased), `POST /login` `{"token":"tk-1"}` + `Set-Cookie: sid=s1`, `GET /me`
/// `{"me":"ann"}`, `GET /plain` `ok`, `GET /status/404` 404, `GET /slow` after 1.5 s,
/// `GET /big` a 9 MiB body.
pub fn fixture_server() -> Server {
    serve(|hit| match (hit.method.as_str(), hit.path()) {
        ("POST", "/echo") => {
            let json: serde_json::Value =
                serde_json::from_slice(&hit.body).unwrap_or(serde_json::Value::Null);
            let args: serde_json::Map<String, serde_json::Value> = query_pairs(&hit.target)
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(v)))
                .collect();
            let headers: serde_json::Map<String, serde_json::Value> = hit
                .headers
                .iter()
                .map(|(k, v)| (k.to_lowercase(), serde_json::Value::String(v.clone())))
                .collect();
            let body = serde_json::json!({ "json": json, "args": args, "headers": headers });
            Reply::json(200, &body.to_string())
        }
        ("POST", "/login") => {
            Reply::json(200, r#"{"token":"tk-1"}"#).header("Set-Cookie", "sid=s1; Path=/")
        }
        ("GET", "/me") => Reply::json(200, r#"{"me":"ann"}"#),
        ("GET", "/plain") => Reply::ok(),
        ("GET", "/status/404") => Reply::new(404, ""),
        ("GET", "/slow") => Reply::ok().delayed(Duration::from_millis(1500)),
        ("GET", "/big") => Reply::new(200, vec![b'a'; BIG_BYTES]),
        _ => Reply::new(404, ""),
    })
}

/// Requests the server received on `path`.
pub fn hits_on(server: &Server, path: &str) -> Vec<Hit> {
    server
        .hits()
        .into_iter()
        .filter(|h| h.path() == path)
        .collect()
}

/// Query value `key` of a received request.
pub fn query_of(hit: &Hit, key: &str) -> Option<String> {
    query_pairs(&hit.target)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

// ---------------------------------------------------------------- scripts of the fixture

pub const COLLECTION_PRE: &str = r#"pm.collectionVariables.set("calls", String(Number(pm.collectionVariables.get("calls")) + 1));"#;
pub const COLLECTION_POST: &str =
    r#"pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));"#;
pub const USERS_PRE: &str = r#"pm.variables.set("page", "2");"#;
pub const ECHO_PRE: &str = r#"pm.request.headers.add({key: "X-Trace", value: "t-" + pm.collectionVariables.get("calls")});"#;
pub const ECHO_POST: &str = concat!(
    "const res = pm.response.json();\n",
    "pm.test(\"echoes name\", () => pm.expect(res.json.name).to.eql(\"Sendrook\"));\n",
    "pm.test(\"status 200\", () => pm.response.to.have.status(200));\n",
    "pm.environment.set(\"lastUser\", res.json.name);\n",
    "console.log(\"lastUser =\", JSON.stringify(pm.environment.get(\"lastUser\")));",
);
pub const LOGIN_POST: &str = r#"pm.test("login ok", () => pm.expect(pm.response.code).to.equal(200)); console.log("login done");"#;
pub const ME_POST: &str =
    r#"pm.test("me ok", () => pm.expect(pm.response.json().me).to.equal("ann"));"#;
pub const MISSING_POST: &str = r#"pm.test("found", () => pm.response.to.have.status(200));"#;
pub const BROKEN_PRE: &str = r#"throw new Error("boom");"#;
pub const POST_BROKEN_POST: &str = "pm.test(\"first\", () => {});\nthrow new Error(\"late\");";
pub const LOOP_PRE: &str = "while (true) {}";
pub const HOG_PRE: &str = r#"const a = []; while (true) a.push("x".repeat(1e6));"#;
pub const FETCHER_PRE: &str = concat!(
    "pm.sendRequest({url: pm.environment.get(\"baseUrl\") + \"/login\", method: \"POST\"}, (err, res) => { pm.variables.set(\"tok\", res.json().token); console.log(err === null, res.code); });\n",
    "pm.sendRequest(pm.environment.get(\"baseUrl\") + \"/me\", (err, res) => console.log(\"me\", res.json().me));",
);
pub const ENV_CHAIN_PRE: &str = r#"pm.environment.set("fresh", "f-1"); pm.collectionVariables.set("cv", "c-1"); pm.environment.set("token", "s3-new");"#;

/// The `scripts:` key of the hand-written `Legacy` file (Postman event list).
pub const LEGACY_SCRIPTS_YAML: &str = concat!(
    "scripts:\n",
    "- listen: prerequest\n",
    "  script:\n",
    "    exec:\n",
    "    - 'pm.variables.set(\"a\", \"1\");'\n",
    "    - 'pm.variables.set(\"b\", \"2\");'\n",
    "- listen: test\n",
    "  script:\n",
    "    exec: 'pm.test(\"legacy\", () => {});'\n",
);

pub const SECRET: &str = "s3cret";

pub fn pre(code: &str) -> Scripts {
    Scripts {
        pre_request: code.into(),
        ..Scripts::default()
    }
}

pub fn post(code: &str) -> Scripts {
    Scripts {
        post_response: code.into(),
        ..Scripts::default()
    }
}

pub fn both(pre_request: &str, post_response: &str) -> Scripts {
    Scripts {
        pre_request: pre_request.into(),
        post_response: post_response.into(),
        ..Scripts::default()
    }
}

pub fn scripted(mut r: Request, scripts: Scripts) -> Request {
    r.scripts = scripts;
    r
}

pub fn json_body(mut r: Request, text: &str) -> Request {
    r.body = Body::Raw {
        lang: RawLang::Json,
        text: text.into(),
        extra: Extra::new(),
    };
    r
}

// ---------------------------------------------------------------- team-api

/// Ids of the `team-api` items.
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub dev: Id,
    pub team: Id,
    pub users: Id,
    pub echo: Id,
    pub login: Id,
    pub me: Id,
    pub missing: Id,
    pub broken: Id,
    pub post_broken: Id,
    pub looping: Id,
    pub hog: Id,
    pub fetcher: Id,
    pub env_chain: Id,
    pub legacy: Id,
    pub statics: Id,
    pub ping: Id,
}

/// The `team-api` model for a server at `base` (without `Legacy`'s scripts, which are
/// written by hand into its file by [`write_team`]).
pub fn team_model(base: &str) -> (Workspace, Ids) {
    let url = |path: &str| format!("{{{{baseUrl}}}}{path}");
    let echo = scripted(
        json_body(
            request("Echo user", "POST", &url("/echo?page={{page}}")),
            r#"{"name":"Sendrook"}"#,
        ),
        both(ECHO_PRE, ECHO_POST),
    );
    let login = scripted(request("Login", "POST", &url("/login")), post(LOGIN_POST));
    let me = scripted(
        with_headers(
            request("Me", "GET", &url("/me")),
            &[(
                "Authorization",
                r#"Bearer {{response("Login", "missing").body.token}}"#,
            )],
        ),
        post(ME_POST),
    );
    let missing = scripted(
        request("Missing", "GET", &url("/status/404")),
        post(MISSING_POST),
    );
    let broken = scripted(request("Broken", "GET", &url("/plain")), pre(BROKEN_PRE));
    let post_broken = scripted(
        request("Post broken", "GET", &url("/plain")),
        post(POST_BROKEN_POST),
    );
    let looping = scripted(request("Loop", "GET", &url("/plain")), pre(LOOP_PRE));
    let hog = scripted(request("Hog", "GET", &url("/plain")), pre(HOG_PRE));
    let fetcher = scripted(
        with_headers(
            request("Fetcher", "GET", &url("/plain")),
            &[("X-Tok", "{{tok}}")],
        ),
        pre(FETCHER_PRE),
    );
    let env_chain = scripted(
        json_body(
            with_headers(
                request("Env chain", "POST", &url("/echo?fresh={{fresh}}&cv={{cv}}")),
                &[("X-Token", "{{token}}")],
            ),
            "{}",
        ),
        pre(ENV_CHAIN_PRE),
    );
    let legacy = request("Legacy", "GET", &url("/plain"));
    let ping = request("Ping", "GET", &url("/plain"));

    let mut users = folder("Users", vec![Item::Request(echo.clone())]);
    users.scripts = pre(USERS_PRE);
    let mut team = collection(
        "Team API",
        vec![
            Item::Folder(users.clone()),
            Item::Request(login.clone()),
            Item::Request(me.clone()),
            Item::Request(missing.clone()),
            Item::Request(broken.clone()),
            Item::Request(post_broken.clone()),
            Item::Request(looping.clone()),
            Item::Request(hog.clone()),
            Item::Request(fetcher.clone()),
            Item::Request(env_chain.clone()),
            Item::Request(legacy.clone()),
        ],
    );
    team.variables = vec![var("calls", "0")];
    team.scripts = both(COLLECTION_PRE, COLLECTION_POST);
    let statics = collection("Static", vec![Item::Request(ping.clone())]);

    let dev = environment(
        "Development",
        vec![
            var("baseUrl", base),
            var("lastUser", ""),
            secret_var("token"),
        ],
    );
    let mut ws = workspace(vec![team.clone(), statics.clone()]);
    ws.name = "team-api".into();
    ws.environments.push(dev.clone());
    let ids = Ids {
        dev: dev.id,
        team: team.id,
        users: users.id,
        echo: echo.id,
        login: login.id,
        me: me.id,
        missing: missing.id,
        broken: broken.id,
        post_broken: post_broken.id,
        looping: looping.id,
        hog: hog.id,
        fetcher: fetcher.id,
        env_chain: env_chain.id,
        legacy: legacy.id,
        statics: statics.id,
        ping: ping.id,
    };
    (ws, ids)
}

/// Writes `ws` into `dir` as `team-api` is laid out: `.git/`, `Legacy`'s file with the
/// Postman `scripts:` list and the manifest at `format_version: 4`.
pub fn write_team(dir: &Path, ws: &Workspace, git: bool) {
    save_workspace(dir, ws);
    if git {
        fs::create_dir_all(dir.join(".git")).unwrap();
    }
    if let Some(legacy) = find_req_file(dir, "Legacy") {
        let mut text = fs::read_to_string(&legacy).unwrap();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(LEGACY_SCRIPTS_YAML);
        fs::write(&legacy, text).unwrap();
    }
    let manifest = dir.join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    let patched: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                "format_version: 4".to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    fs::write(&manifest, patched.join("\n") + "\n").unwrap();
}

/// The `.req.yaml` file whose `name:` is `name`.
pub fn find_req_file(dir: &Path, name: &str) -> Option<PathBuf> {
    files(dir).into_keys().find_map(|rel| {
        let path = dir.join(&rel);
        (rel.ends_with(".req.yaml")
            && fs::read_to_string(&path)
                .unwrap()
                .lines()
                .any(|l| l == format!("name: {name}") || l == format!("name: '{name}'")))
        .then_some(path)
    })
}

/// The open `team-api`: its folder, data dir (settings + history), secret store,
/// server and engine (environment `Development` selected, `token` = `s3cret`).
pub struct Team {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub server: Server,
    pub engine: Engine,
    pub ws: Workspace,
    pub ids: Ids,
}

pub struct TeamOptions {
    pub limits: Limits,
    pub git: bool,
    pub select_env: bool,
}

impl Default for TeamOptions {
    fn default() -> Self {
        TeamOptions {
            limits: Limits::default(),
            git: true,
            select_env: true,
        }
    }
}

/// The protocols the composition roots register: MQTT.
pub fn mqtt_protocols() -> ProtocolRegistry {
    let mut protocols = ProtocolRegistry::default();
    protocols.register(Arc::new(sendrook_proto_mqtt::MqttProtocol::default()));
    protocols
}

pub fn team_options(store: &Arc<MemoryStore>, data: &Path, limits: Limits) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        script_limits: limits,
        protocols: mqtt_protocols(),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// `team-api` as the fixture describes it (not trusted).
pub async fn team() -> Team {
    team_with(TeamOptions::default(), |_, _| {}).await
}

/// `team-api` already trusted.
pub async fn trusted() -> Team {
    let t = team().await;
    t.trust().await;
    t
}

/// `team-api` with `edit` applied to the model before it is written.
pub async fn team_with(options: TeamOptions, edit: impl FnOnce(&mut Workspace, &Ids)) -> Team {
    let server = fixture_server();
    let (mut ws, ids) = team_model(&server.base);
    edit(&mut ws, &ids);
    let dir = tempfile::tempdir().unwrap();
    write_team(dir.path(), &ws, options.git);
    let data = tempfile::tempdir().unwrap();
    let store = store();
    let engine = Engine::with_shared(
        EngineShared::new(team_options(&store, data.path(), options.limits)).unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
    if options.select_env {
        engine.select_environment(Some(ids.dev)).await.unwrap();
    }
    engine
        .secret_set(
            SecretScope::Environment { id: ids.dev },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    Team {
        dir,
        data,
        store,
        server,
        engine,
        ws,
        ids,
    }
}

impl Team {
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub async fn trust(&self) {
        self.engine
            .set_workspace_trust(TrustDecision::Trust)
            .await
            .unwrap();
    }

    /// A new engine (same settings file, data dir and secret store) opening the same folder.
    pub async fn reopen(&self, limits: Limits) -> Engine {
        let engine = Engine::with_shared(
            EngineShared::new(team_options(&self.store, self.data.path(), limits)).unwrap(),
        );
        engine.open_workspace(self.root()).await.unwrap();
        engine.select_environment(Some(self.ids.dev)).await.unwrap();
        engine
    }

    pub async fn send(&self, id: Id) -> Result<ExecutionResult, EngineError> {
        self.send_ctx(id, SendContext::default()).await
    }

    pub async fn send_mode(
        &self,
        id: Id,
        mode: UntrustedScripts,
    ) -> Result<ExecutionResult, EngineError> {
        self.send_ctx(id, ctx(mode)).await
    }

    pub async fn send_ctx(&self, id: Id, ctx: SendContext) -> Result<ExecutionResult, EngineError> {
        self.engine.execute(id, ctx, CancellationToken::new()).await
    }

    /// Sends and expects a completed exchange.
    pub async fn ok(&self, id: Id) -> Done {
        done(self.send(id).await.unwrap())
    }

    pub async fn local(&self) -> LocalState {
        self.engine.local_state().await.unwrap()
    }

    /// `env_values` of `Development` in `local.yaml`.
    pub async fn dev_values(&self) -> BTreeMap<String, String> {
        self.local()
            .await
            .env_values
            .get(&self.ids.dev)
            .cloned()
            .unwrap_or_default()
    }

    pub fn secret(&self, key: &str) -> Option<String> {
        got(
            &self.store,
            &sendrook_storage::secret_key(
                &self.ws.id,
                &SecretScope::Environment { id: self.ids.dev },
                key,
            ),
        )
    }

    /// Every file of the workspace folder (`.sendrook/` excluded) with its bytes.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        files(self.root())
    }

    pub fn local_yaml(&self) -> String {
        fs::read_to_string(self.root().join(".sendrook/local.yaml")).unwrap_or_default()
    }
}

pub fn ctx(mode: UntrustedScripts) -> SendContext {
    SendContext {
        untrusted_scripts: mode,
        ..SendContext::default()
    }
}

pub fn strict_ctx() -> SendContext {
    SendContext {
        strict: true,
        ..SendContext::default()
    }
}

pub fn short_limits(timeout_ms: u64) -> Limits {
    Limits {
        timeout_ms,
        ..Limits::default()
    }
}

// ---------------------------------------------------------------- results

/// A completed exchange.
#[derive(Debug)]
pub struct Done {
    pub response: Response,
    pub sent: SentRequest,
    pub warnings: Vec<Diagnostic>,
    pub tests: Vec<TestResult>,
    pub script_logs: Vec<ConsoleScriptLog>,
}

pub fn done(r: ExecutionResult) -> Done {
    match r {
        ExecutionResult::Completed {
            response,
            sent,
            warnings,
            tests,
            script_logs,
            ..
        } => Done {
            response,
            sent,
            warnings,
            tests,
            script_logs,
        },
        ExecutionResult::Cancelled => panic!("unexpected cancel"),
    }
}

/// `(name, passed)` of each test, in run order.
pub fn verdicts(tests: &[TestResult]) -> Vec<(String, bool)> {
    tests.iter().map(|t| (t.name.clone(), t.passed)).collect()
}

pub fn pass(names: &[&str]) -> Vec<(String, bool)> {
    names.iter().map(|n| (n.to_string(), true)).collect()
}

pub fn log_texts(logs: &[ConsoleScriptLog]) -> Vec<String> {
    logs.iter().map(|l| l.text.clone()).collect()
}

pub fn arg<'a>(d: &'a Diagnostic, key: &str) -> Option<&'a str> {
    d.args.get(key).map(String::as_str)
}

/// `script.error` / `script.timeout` / … error of a send, with its args.
pub fn script_err<T: std::fmt::Debug>(
    r: Result<T, EngineError>,
) -> (String, BTreeMap<String, String>) {
    let e = r.expect_err("expected an error");
    (e.code().to_string(), e.args())
}

pub fn echoed(server: &Server) -> serde_json::Value {
    let hit = hits_on(server, "/echo").pop().expect("no /echo request");
    serde_json::from_slice(&hit.body).unwrap_or(serde_json::Value::Null)
}

// ---------------------------------------------------------------- old Postman file

pub const OLD_POSTMAN: &str = r#"{
  "info": {
    "name": "Old API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "event": [
    { "listen": "prerequest", "script": { "type": "text/javascript", "exec": ["pm.environment.set(\"seen\", \"1\");"] } }
  ],
  "item": [
    {
      "name": "Get",
      "event": [
        { "listen": "test", "script": { "type": "text/javascript", "exec": ["pm.test(\"is 200\", function () {", "  pm.response.to.have.status(200);", "});"] } },
        { "listen": "beforeQuery", "script": { "type": "text/javascript", "exec": ["odd();"] } }
      ],
      "request": { "method": "GET", "url": "{{baseUrl}}/plain" }
    }
  ]
}"#;

/// `old.postman_collection.json` written into a temp dir.
pub fn old_postman_file() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.postman_collection.json");
    fs::write(&path, OLD_POSTMAN).unwrap();
    (dir, path)
}

/// A Postman v2.1 collection without any script.
pub const PLAIN_POSTMAN: &str = r#"{
  "info": {
    "name": "Plain API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "item": [ { "name": "Plain", "request": { "method": "GET", "url": "http://127.0.0.1:9/plain" } } ]
}"#;

/// Previews `bytes` as `file_name` and commits every item at the workspace root.
pub async fn import_all(engine: &Engine, bytes: &[u8], file_name: &str) {
    let batch = engine
        .import_preview(bytes.to_vec(), file_name.into())
        .await
        .unwrap();
    let keys: Vec<String> = batch
        .sources
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.key.clone()))
        .collect();
    let rev = engine.environments().await.unwrap().revision;
    engine
        .import_commit(batch.id, sendrook_model::ParentRef::Workspace, keys, rev)
        .await
        .unwrap();
}

// ---------------------------------------------------------------- variants

/// `{{baseUrl}}<path>`.
pub fn at(path: &str) -> String {
    format!("{{{{baseUrl}}}}{path}")
}

/// Adds collection `Lab` (no scripts of its own) holding `requests`.
pub fn add_lab(ws: &mut Workspace, requests: Vec<Request>) {
    ws.collections.push(collection(
        "Lab",
        requests.into_iter().map(Item::Request).collect(),
    ));
}

/// `team-api` (trusted) plus collection `Lab` holding `requests`.
pub async fn trusted_lab(requests: Vec<Request>) -> Team {
    let t = team_with(TeamOptions::default(), |ws, _| add_lab(ws, requests)).await;
    t.trust().await;
    t
}

/// The `_collection.yaml` / `_folder.yaml` (`meta`) whose `name:` is `name`.
pub fn find_meta_file(dir: &Path, meta: &str, name: &str) -> PathBuf {
    files(dir)
        .into_keys()
        .map(|rel| dir.join(rel))
        .find(|p| {
            p.file_name().is_some_and(|f| f == meta)
                && fs::read_to_string(p)
                    .unwrap()
                    .lines()
                    .any(|l| l == format!("name: {name}") || l == format!("name: '{name}'"))
        })
        .unwrap_or_else(|| panic!("no {meta} named {name}"))
}

/// Applies `f` to the request `id` of `ws`.
pub fn edit_req(ws: &mut Workspace, id: Id, f: impl FnOnce(&mut Request)) {
    fn find(items: &mut [Item], id: Id) -> Option<&mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r),
            Item::Folder(fo) => find(&mut fo.items, id),
            _ => None,
        })
    }
    let r = ws
        .collections
        .iter_mut()
        .find_map(|c| find(&mut c.items, id))
        .expect("no such request");
    f(r);
}
