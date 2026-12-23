//! Fixture of the agent suite of the app, a module of the `acceptance` binary:
//! server S (`EchoServer`), machine E writing workspaces W (`Shop`: `Post JSON`,
//! `Echo`), V (`Other`: `Ping`) and U (`Shop` shape, never trusted by the app) on disk,
//! fake provider F (Ollama wire, scripted replies), and the app on `MockRuntime` with
//! the answer wait of the permission asks as a parameter (`LONG` 20 s, `SHORT` 300 ms
//! only for the timeout clause).
//!
//! `MockRuntime` emits no focus events, so "focused last" cannot be driven: M1 gets a
//! `workspace-<id>` label and M2 the label `main`, which the plain window rule picks
//! before M1 when no window was ever focused (ties go by label). The app is never
//! focused, so the notifier gets every ask.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_app::monitors::Notifier;
use sendrook_app::{AppOptions, AppState, McpAppOptions};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp_server::{
    BoxFuture, CallCx, Decision, PermissionAsk, PermissionAsker, Tools, Workspaces,
};
use sendrook_model::{
    Auth, BearerAuth, Body, Extra, Id, KeyValue, NewItem, ParentRef, RawLang, RequestEdit,
    SecretScope, TrustDecision, Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_test_support::ai::{EchoServer, FakeFormat, FakeProvider, FakeReply, FakeScript};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::runtime::Runtime;

use crate::support::{Sink, Window, eventually, invoke, ok, on_window};

pub const LONG: Duration = Duration::from_secs(20);
pub const SHORT: Duration = Duration::from_millis(300);
pub const ASK: &str = "mcp-server://ask";
pub const ASK_CLOSED: &str = "mcp-server://ask-closed";
pub const ACTIVITY: &str = "mcp-server://activity";
pub const SECRET: &str = "s3cret";
pub const HEADER_KEY: &str = "k-header-1";
pub const QUERY_KEY: &str = "k-query-1";
pub const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
pub const AI_CLIENT: &str = "Sendrook Assistant";
pub const QUESTION: &str = "find the login request and try it";
/// The ending events of a round.
pub const ENDINGS: [&str; 4] = ["done", "failed", "cancelled", "awaiting_continue"];

/// `text` holds none of the secret or typed credential values.
pub fn assert_no_secret(text: &str) {
    for s in [SECRET, HEADER_KEY, QUERY_KEY] {
        assert!(!text.contains(s), "{s} in:\n{text}");
    }
}

fn must<T>(r: Result<T, EngineError>) -> T {
    r.unwrap_or_else(|e| panic!("{}: {e} {:?}", e.code(), e.args()))
}

// ---------------------------------------------------------------- machine E

pub struct Machine {
    pub tmp: tempfile::TempDir,
    pub base: PathBuf,
    shared: Arc<EngineShared>,
}

impl Machine {
    pub fn new() -> Machine {
        let tmp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(tmp.path()).unwrap();
        for dir in ["cfg", "data"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            data_dir: Some(base.join("data")),
            secret_store: Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        Machine {
            tmp,
            base,
            shared: EngineShared::new(options).unwrap(),
        }
    }

    fn engine(&self) -> Engine {
        Engine::with_shared(Arc::clone(&self.shared))
    }
}

// ---------------------------------------------------------------- workspaces

/// A workspace on disk: its root, the engine of machine E, `Dev` and its requests.
pub struct Ws {
    pub root: PathBuf,
    pub engine: Arc<Engine>,
    pub dev: Id,
    /// `(name, id)` in creation order.
    pub requests: Vec<(String, Id)>,
}

impl Ws {
    pub fn id(&self, name: &str) -> Id {
        (self.requests.iter())
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no request {name}"))
            .1
    }

    /// `{workspace: <root>}`.
    pub fn at(&self) -> Value {
        json!({ "workspace": self.root })
    }

    /// `{workspace: <root>, request_id: <id of name>}`.
    pub fn on(&self, name: &str) -> Value {
        json!({ "workspace": self.root, "request_id": self.id(name).to_string() })
    }
}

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

/// `POST {{base}}<path>?api_key=k-query-1`, `X-Api-Key: k-header-1`, Bearer `{{token}}`.
fn credentialed(path: &str, body: String) -> Vec<RequestEdit> {
    vec![
        RequestEdit::Method("POST".into()),
        RequestEdit::Url(format!("{{{{base}}}}{path}?api_key={QUERY_KEY}")),
        RequestEdit::Headers(vec![KeyValue::new("X-Api-Key", HEADER_KEY)]),
        RequestEdit::Auth(Auth::Bearer(BearerAuth {
            token: "{{token}}".into(),
            prefix: None,
            extra: Extra::new(),
        })),
        RequestEdit::Body(Body::Raw {
            lang: RawLang::Json,
            text: body,
            extra: Extra::new(),
        }),
    ]
}

/// Workspace `<E>/<dir>` named `name` with `Dev` (`base` = S, secret `token`) selected
/// and collection `name` holding `requests`; trusted on machine E when `trusted`.
async fn workspace(
    m: &Machine,
    dir: &str,
    name: &str,
    s_url: &str,
    requests: Vec<(&str, Vec<RequestEdit>)>,
    trusted: bool,
) -> Ws {
    let root = m.base.join(dir);
    let e = m.engine();
    must(
        e.create_workspace(&root, name, WorkspaceTemplate::Empty)
            .await,
    );
    let revision = must(e.environments().await).revision;
    let snap = must(e.create_environment("Dev".into(), revision).await);
    let mut env = (snap.environments.into_iter())
        .find(|v| v.name == "Dev")
        .unwrap();
    env.variables = vec![var("base", s_url, false), var("token", "", true)];
    let dev = env.id;
    must(e.save_environment(env, snap.revision).await);
    must(
        e.secret_set(
            SecretScope::Environment { id: dev },
            "token".into(),
            SECRET.into(),
        )
        .await,
    );
    must(e.select_environment(Some(dev)).await);
    let (coll, _) = must(
        e.create_item(ParentRef::Workspace, NewItem::Collection, name, None)
            .await,
    );
    let mut ids = Vec::new();
    for (req, edits) in requests {
        let (id, _) = must(
            e.create_item(ParentRef::Collection(coll), NewItem::Request, req, None)
                .await,
        );
        for edit in edits {
            must(e.edit_request(id, edit).await);
        }
        must(e.save_request(id).await);
        ids.push((req.to_owned(), id));
    }
    let decision = match trusted {
        true => TrustDecision::Trust,
        false => TrustDecision::Revoke,
    };
    must(e.set_workspace_trust(decision).await);
    Ws {
        root,
        engine: Arc::new(e),
        dev,
        requests: ids,
    }
}

fn shop_requests() -> Vec<(&'static str, Vec<RequestEdit>)> {
    vec![
        (
            "Post JSON",
            credentialed("/post", format!(r#"{{"name":"Sendrook","jwt":"{JWT}"}}"#)),
        ),
        ("Echo", credentialed("/echo", r#"{"t":"{{token}}"}"#.into())),
    ]
}

/// Server S, machine E and workspaces W, V, U on disk.
pub struct World {
    pub rt: Runtime,
    pub s: EchoServer,
    pub m: Machine,
    pub w: Ws,
    pub v: Ws,
    pub u: Ws,
}

pub fn world() -> World {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (s, m, w, v, u) = rt.block_on(async {
        let s = EchoServer::start().await;
        let m = Machine::new();
        let url = s.url();
        let w = workspace(&m, "w", "Shop", &url, shop_requests(), true).await;
        let ping = vec![(
            "Ping",
            vec![
                RequestEdit::Method("POST".into()),
                RequestEdit::Url("{{base}}/post".into()),
            ],
        )];
        let v = workspace(&m, "v", "Other", &url, ping, true).await;
        let u = workspace(&m, "u", "Shop", &url, shop_requests(), false).await;
        (s, m, w, v, u)
    });
    World { rt, s, m, w, v, u }
}

impl World {
    /// `tool(args)` through `AppState.mcp_tools` as `client` from `origin`, on its own
    /// task; the result as `{structuredContent, isError}`.
    pub fn spawn_call(
        &self,
        a: &App,
        client: &str,
        origin: Option<&str>,
        tool: &str,
        args: Value,
    ) -> tokio::task::JoinHandle<Value> {
        let tools = a.tools();
        let (tool, client) = (tool.to_owned(), client.to_owned());
        let origin = origin.map(str::to_owned);
        self.rt.spawn(async move {
            let cx = CallCx {
                client,
                cancel: CancellationToken::new(),
                origin,
            };
            let r = tools.call(&tool, args, cx).await.expect("a tool result");
            json!({ "structuredContent": r.structured, "isError": r.is_error })
        })
    }

    pub fn join(&self, h: tokio::task::JoinHandle<Value>) -> Value {
        self.rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(30), h)
                .await
                .expect("the call ends")
                .unwrap()
        })
    }

    /// Fake provider F on the Ollama wire answering `replies` in order.
    pub fn provider(&self, replies: Vec<FakeReply>) -> FakeProvider {
        self.rt.block_on(FakeProvider::start(FakeScript {
            format: FakeFormat::Ollama,
            replies: VecDeque::from(replies),
            ..FakeScript::default()
        }))
    }
}

/// The code of an `isError` result of [`World::spawn_call`].
pub fn error_code(r: &Value) -> String {
    assert_eq!(r["isError"], json!(true), "{r}");
    r["structuredContent"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

// ---------------------------------------------------------------- replies

/// A call `(id, name, args)` of a scripted reply.
pub fn call(id: &str, name: &str, args: Value) -> (String, String, String) {
    (id.into(), name.into(), args.to_string())
}

pub fn tools(text: &str, calls: Vec<(String, String, String)>) -> FakeReply {
    FakeReply::Tools {
        text: text.into(),
        calls,
    }
}

pub fn text(parts: &[&str]) -> FakeReply {
    FakeReply::Text(parts.iter().map(|p| (*p).to_owned()).collect())
}

/// Demo D of the app: list W, read `Echo`, send `Echo`, answer.
pub fn demo(world: &World) -> Vec<FakeReply> {
    let w = &world.w;
    vec![
        tools("Looking.", vec![call("c1", "list_collections", w.at())]),
        tools("", vec![call("c2", "get_request", w.on("Echo"))]),
        tools("", vec![call("c3", "send_request", w.on("Echo"))]),
        text(&["Login returned ", "200."]),
    ]
}

/// One round that sends `request` of `ws`, then a closing answer.
pub fn send_then_answer(ws: &Ws, request: &str) -> Vec<FakeReply> {
    vec![
        tools("", vec![call("c1", "send_request", ws.on(request))]),
        text(&["Done."]),
    ]
}

// ---------------------------------------------------------------- app

#[derive(Default)]
pub struct Notes(pub Mutex<Vec<(String, String)>>);

impl Notifier for Notes {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

/// The app (no window yet); permission asks wait `wait`.
pub struct App {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    _data: tempfile::TempDir,
}

/// The settings file holds `{"language": lang}` before setup: a language changed
/// later rebuilds the native menu, which `MockRuntime` tests cannot do.
pub fn build(wait: Duration, lang: &str) -> App {
    let data = tempfile::tempdir().unwrap();
    let settings = json!({ "language": lang }).to_string();
    fs::write(data.path().join("settings.json"), settings).unwrap();
    let options = AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: None,
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: McpAppOptions {
            secrets: Arc::new(MemoryStore::default()),
            port_override: Some(0),
            ask_timeout: wait,
        },
    };
    let context = tauri::test::mock_context(tauri::test::noop_assets());
    let app = sendrook_app::build_app(tauri::test::mock_builder(), options)
        .build(context)
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    App { app, _data: data }
}

impl App {
    pub fn window(&self, label: &str) -> Window {
        tauri::WebviewWindowBuilder::new(&*self.app, label, Default::default())
            .build()
            .unwrap()
    }

    pub fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    pub fn tools(&self) -> Arc<dyn Tools> {
        Arc::clone(&self.state().mcp_tools)
    }
}

pub fn workspace_label() -> String {
    format!("workspace-{}", Id::new())
}

/// Main window `label` showing `root`, booted.
pub fn main_on(a: &App, label: &str, root: &Path) -> Window {
    let w = a.window(label);
    ok(&w, "workspace_open", json!({ "path": root }));
    ok(&w, "window_bootstrap", json!({}));
    w
}

/// Writes the user settings through `settings_set` after `edit`.
pub fn edit_settings(w: &Window, edit: impl FnOnce(&mut Value)) {
    let snap = ok(w, "settings_get", json!({}));
    let mut settings = snap["settings"].clone();
    edit(&mut settings);
    ok(
        w,
        "settings_set",
        json!({ "settings": settings, "expectedRevision": snap["revision"] }),
    );
}

/// The app trusts W and V (U stays untrusted), sets the `token` secret of W's `Dev`
/// (a secret goes to the engine of `w`, which shows W; V's `Ping` uses no secret),
/// lists W, V, U as recent and uses Ollama at `base` with model `m1`.
fn configure(world: &World, w: &Window, base: &str) {
    for ws in [&world.w, &world.v] {
        ok(
            w,
            "workspace_trust_set",
            json!({ "decision": "trust", "path": ws.root }),
        );
    }
    ok(
        w,
        "secret_set",
        json!({
            "scope": { "type": "environment", "id": world.w.dev },
            "key": "token",
            "value": SECRET,
        }),
    );
    let recent = [&world.w, &world.v, &world.u].map(|ws| ws.root.display().to_string());
    edit_settings(w, |s| {
        s["recent_workspaces"] = json!(recent);
        s["ai"] = json!({
            "provider": "ollama",
            "ollama": { "base_url": base, "models": ["m1"] },
        });
    });
}

/// The app with main window M1 (booted, label `workspace-<id>`) on W and F answering
/// `script(world)`; asks wait `wait`; `asks` = `mcp-server://ask` delivered to M1.
pub struct Fx {
    pub world: World,
    pub a: App,
    pub f: FakeProvider,
    pub m1: Window,
    pub asks: Sink,
}

pub fn fx(wait: Duration, script: impl FnOnce(&World) -> Vec<FakeReply>) -> Fx {
    fx_in(wait, "en", script)
}

/// [`fx`] with the app language `lang`.
pub fn fx_in(wait: Duration, lang: &str, script: impl FnOnce(&World) -> Vec<FakeReply>) -> Fx {
    let world = world();
    let f = world.provider(script(&world));
    let a = build(wait, lang);
    let m1 = main_on(&a, &workspace_label(), &world.w.root);
    configure(&world, &m1, &f.base_url());
    let asks = on_window(&m1, ASK);
    Fx {
        world,
        a,
        f,
        m1,
        asks,
    }
}

impl Fx {
    /// Main window M2 (label `main`, booted, opened after M1) showing `root`.
    pub fn m2_on(&self, root: &Path) -> Window {
        main_on(&self.a, "main", root)
    }

    /// The bodies F received, as text.
    pub fn bodies(&self) -> Vec<String> {
        (self.f.requests().into_iter())
            .map(|c| String::from_utf8(c.body).unwrap())
            .collect()
    }
}

pub fn nth(sink: &Sink, n: usize) -> Value {
    eventually(&format!("event {n}"), || sink.all().get(n - 1).cloned())
}

pub fn answer(w: &Window, ask: &Value, allow: bool) -> Result<Value, Value> {
    invoke(
        w,
        "mcp_server_answer",
        json!({ "id": ask["id"], "allow": allow }),
    )
}

/// Nothing more arrives on `sink` for a while.
pub fn stays(sink: &Sink, len: usize) {
    thread::sleep(Duration::from_millis(500));
    assert_eq!(sink.all().len(), len, "{:?}", sink.all());
}

// ---------------------------------------------------------------- agent rounds

/// `AiAsk` of the agent with `question`, continuing `conversation`.
pub fn ask_json(question: &str, conversation: Option<&str>) -> Value {
    json!({
        "request_id": null, "snapshot_id": null, "include_body": false,
        "include_error": false, "question": question, "locale": "en",
        "conversation_id": conversation, "agent": true,
    })
}

/// `ai_prepare` of the agent from `w`; the preview.
pub fn prepare(w: &Window, conversation: Option<&str>) -> Value {
    ok(
        w,
        "ai_prepare",
        json!({ "ask": ask_json(QUESTION, conversation) }),
    )
}

/// One `ai_send` running on its own thread, with the events of its stream.
pub struct Round {
    pub sink: Sink,
    pub sid: String,
    handle: Option<thread::JoinHandle<Result<Value, Value>>>,
}

/// Sends `preview` from `w` as stream `sid`.
pub fn send(w: &Window, preview: &Value, sid: &str) -> Round {
    let sink = on_window(w, &format!("ai://{sid}"));
    let args = json!({ "previewId": preview["preview_id"], "streamId": sid });
    let sender = w.clone();
    let handle = thread::spawn(move || invoke(&sender, "ai_send", args));
    Round {
        sink,
        sid: sid.to_owned(),
        handle: Some(handle),
    }
}

impl Round {
    /// The first event of type `kind` (waits for it).
    pub fn first(&self, kind: &str) -> Value {
        self.sink.wait(kind, |v| v["type"] == kind)
    }

    /// The `tool_result` of `tool` (waits for it).
    pub fn result_of(&self, tool: &str) -> Value {
        self.sink.wait(&format!("tool_result {tool}"), |v| {
            v["type"] == "tool_result" && v["tool"] == tool
        })
    }

    /// The ending event, once `ai_send` resolved without error; exactly one ending event.
    pub fn end(mut self) -> Value {
        let end = self.sink.wait("an ending event", |v| {
            ENDINGS.iter().any(|e| v["type"] == *e)
        });
        let r = self.handle.take().unwrap().join().unwrap();
        assert!(r.is_ok(), "ai_send: {r:?}");
        let all = self.sink.all();
        let endings = (all.iter())
            .filter(|v| ENDINGS.iter().any(|e| v["type"] == *e))
            .count();
        assert_eq!(endings, 1, "{all:?}");
        assert_eq!(all.last(), Some(&end), "{all:?}");
        end
    }
}

/// Sends `preview` from `w` as `sid` to its ending event, which must be `kind`.
pub fn round(w: &Window, preview: &Value, sid: &str, kind: &str) -> (Value, Vec<Value>) {
    let r = send(w, preview, sid);
    let sink = r.sink.clone();
    let end = r.end();
    assert_eq!(end["type"], kind, "{end}");
    (end, sink.all())
}

/// Rounds 1 and 2 of demo D from M1 (reads only); the preview of round 3.
pub fn demo_reads(f: &Fx) -> Value {
    let p1 = prepare(&f.m1, None);
    let (end, _) = round(&f.m1, &p1, "s1", "awaiting_continue");
    let (end, _) = round(&f.m1, &end["next"], "s2", "awaiting_continue");
    end["next"].clone()
}

/// Demo D from M1 to its end, allowing the send; the ending events of the 4 rounds.
pub fn full_demo(f: &Fx) -> Vec<Value> {
    let p3 = demo_reads(f);
    let r3 = send(&f.m1, &p3, "s3");
    let ask = nth(&f.asks, 1);
    answer(&f.m1, &ask, true).unwrap();
    let end3 = r3.end();
    assert_eq!(end3["type"], "awaiting_continue", "{end3}");
    let (end4, _) = round(&f.m1, &end3["next"], "s4", "done");
    vec![end3, end4]
}

// ---------------------------------------------------------------- lib fakes

/// Fake workspaces: `trusted()` is exactly the roots given.
pub struct Trusted(pub Vec<(PathBuf, Arc<Engine>)>);

impl Workspaces for Trusted {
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

/// Fake asker: records every ask and denies it.
#[derive(Default)]
pub struct Recorder(pub Mutex<Vec<PermissionAsk>>);

impl PermissionAsker for Recorder {
    fn ask(&self, ask: PermissionAsk, _cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        self.0.lock().unwrap().push(ask);
        Box::pin(async { Decision::Deny })
    }
}
