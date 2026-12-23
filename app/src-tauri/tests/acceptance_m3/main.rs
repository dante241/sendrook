#![cfg(feature = "acceptance")]
//! Phase M3 (env-vars) acceptance suite for the desktop adapter, black-box
//! through `sendrook_app::build_app` on `MockRuntime` (real engine, localhost
//! HTTP server recording every request) plus static checks of the IPC contract.
//! Tests are named after the acceptance clause code.

mod config;
mod contract;
mod events;
mod prompt;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow};

pub(crate) type Window = WebviewWindow<MockRuntime>;

pub(crate) fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub(crate) fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

// ---------------------------------------------------------------- app harness

pub(crate) struct Harness {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    _data: tempfile::TempDir,
}

pub(crate) fn harness() -> Harness {
    let data = tempfile::tempdir().unwrap();
    let app = sendrook_app::build_app(
        mock_builder(),
        sendrook_app::AppOptions {
            data_dir: data.path().to_path_buf(),
            transform_worker: Some(PathBuf::from(env!("CARGO_BIN_EXE_sendrook-app"))),
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        },
    )
    .build(crate::context())
    .map(sendrook_app::ReleaseOnDrop)
    .unwrap();
    let main = match app.get_webview_window("main") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap(),
    };
    Harness {
        app,
        main,
        _data: data,
    }
}

#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";

/// Invokes `cmd` as the webview `w` would; `Err` is the IPC error value.
pub(crate) fn invoke(w: &Window, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: LOCAL_ORIGIN.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

pub(crate) fn ok(w: &Window, cmd: &str, args: Value) -> Value {
    invoke(w, cmd, args).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

/// The IPC error value of a call expected to fail.
pub(crate) fn err(w: &Window, cmd: &str, args: Value) -> Value {
    match invoke(w, cmd, args) {
        Ok(v) => panic!("{cmd} unexpectedly succeeded with {v}"),
        Err(e) => e,
    }
}

impl Harness {
    pub fn ok(&self, cmd: &str, args: Value) -> Value {
        ok(&self.main, cmd, args)
    }

    pub fn err(&self, cmd: &str, args: Value) -> Value {
        err(&self.main, cmd, args)
    }

    /// The window `label` created by the app.
    pub fn window(&self, label: &str) -> Window {
        wait_for(Duration::from_secs(5), || {
            self.app.get_webview_window(label)
        })
        .unwrap_or_else(|| panic!("window {label} was not created"))
    }

    /// Opens `path` in a new window from `from`; returns the new window.
    pub fn open_workspace_window(&self, from: &Window, path: &Path) -> Window {
        let receipt = ok(
            from,
            "window_open",
            json!({ "target": { "type": "workspace", "path": path } }),
        );
        self.window(receipt["label"].as_str().unwrap())
    }

    /// Opens `request` of `from`'s workspace in a new window; returns the new window.
    pub fn open_request_window(&self, from: &Window, request: &str) -> Window {
        let receipt = ok(
            from,
            "window_open",
            json!({ "target": { "type": "request", "request_id": request } }),
        );
        self.window(receipt["label"].as_str().unwrap())
    }
}

pub(crate) fn wait_for<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() > deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---------------------------------------------------------------- workspace fixtures

/// A workspace with collection `Users` holding request `List users`.
pub(crate) struct Ws {
    pub dir: WsDir,
    pub collection: String,
    pub request: String,
}

impl Ws {
    pub fn root(&self) -> PathBuf {
        dunce::canonicalize(self.dir.path()).unwrap()
    }

    pub fn file(&self, rel: &str) -> PathBuf {
        self.root().join(rel)
    }
}

/// Creates the workspace from window `w` (which becomes bound to it) with the
/// request pointing at `url`.
pub(crate) fn workspace(w: &Window, url: &str) -> Ws {
    let dir = create_workspace(w, "Acceptance M3");
    let collection = create(w, json!("Workspace"), "Collection", "Users");
    let request = create(
        w,
        json!({ "Collection": collection }),
        "Request",
        "List users",
    );
    ok(
        w,
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    ok(w, "request_save", json!({ "id": request }));
    Ws {
        dir,
        collection,
        request,
    }
}

/// A workspace folder `workspace_create` made inside a temporary parent (removed with it).
pub(crate) struct WsDir {
    _parent: tempfile::TempDir,
    root: PathBuf,
}

impl WsDir {
    pub fn path(&self) -> &Path {
        &self.root
    }
}

/// Creates the empty workspace `name` (folder `<name>` in a new temporary parent) from window `w`.
pub(crate) fn create_workspace(w: &Window, name: &str) -> WsDir {
    let parent = tempfile::tempdir().unwrap();
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent.path(), "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    WsDir {
        root: parent.path().join(name),
        _parent: parent,
    }
}

pub(crate) fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_string()
}

/// Every file under `dir` (relative path → bytes), skipping `.sendrook/`.
pub(crate) fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// Relative paths of files under `dir` named `name` whose text contains `needle`.
pub(crate) fn files_named_containing(dir: &Path, name: &str, needle: &str) -> Vec<String> {
    files(dir)
        .into_iter()
        .filter(|(rel, bytes)| {
            rel.rsplit('/').next() == Some(name) && String::from_utf8_lossy(bytes).contains(needle)
        })
        .map(|(rel, _)| rel)
        .collect()
}

// ---------------------------------------------------------------- variables over IPC

pub(crate) fn var(key: &str, value: &str) -> Value {
    json!({ "key": key, "value": value })
}

pub(crate) fn prompt_var(key: &str, default: &str) -> Value {
    json!({ "key": key, "value": default, "prompt": true })
}

/// Current `vars_revision` of the window's workspace.
pub(crate) fn revision(w: &Window) -> u64 {
    ok(w, "env_list", json!({}))["revision"].as_u64().unwrap()
}

/// The environment named `name` in an `EnvironmentSnapshot`.
pub(crate) fn env_named(snapshot: &Value, name: &str) -> Value {
    snapshot["environments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no environment {name} in {snapshot}"))
}

/// Creates environment `name` with `variables`; returns its id.
pub(crate) fn add_env(w: &Window, name: &str, variables: Value) -> String {
    let snap = ok(
        w,
        "env_create",
        json!({ "name": name, "expectedRevision": revision(w) }),
    );
    let mut env = env_named(&snap, name);
    env["variables"] = variables;
    ok(
        w,
        "env_save",
        json!({ "environment": env, "expectedRevision": snap["revision"] }),
    );
    env["id"].as_str().unwrap().to_string()
}

pub(crate) fn set_globals(w: &Window, variables: Value) -> Value {
    ok(
        w,
        "globals_set",
        json!({ "variables": variables, "expectedRevision": revision(w) }),
    )
}

// ---------------------------------------------------------------- events

#[derive(Clone, Default)]
pub(crate) struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// Waits for an event matching `pred`.
    pub fn wait_match(&self, timeout: Duration, pred: impl Fn(&Value) -> bool) -> Option<Value> {
        wait_for(timeout, || self.all().into_iter().find(|v| pred(v)))
    }
}

/// Events delivered to listeners of window `w` (targeted at it, or global).
pub(crate) fn on_window(w: &Window, event: &str) -> Events {
    let ev = Events::default();
    let store = Arc::clone(&ev.0);
    listen_live(w, event, move |v| store.lock().unwrap().push(v));
    ev
}

fn is_terminal(v: &Value) -> bool {
    !matches!(v, Value::String(s) if s == "Started")
}

/// Sends request `id` in a new tab with `answers`; returns the terminal `ResponseEvent`.
pub(crate) fn send(w: &Window, id: &str, answers: Value) -> Value {
    let tab = new_id();
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": id, "promptAnswers": answers, "remember": false }),
    );
    wait_for(Duration::from_secs(60), || {
        ev.all().into_iter().find(is_terminal)
    })
    .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()))
}

/// The `ResponseView` of a `Completed` event.
pub(crate) fn completed(event: &Value) -> Value {
    event
        .get("Completed")
        .cloned()
        .unwrap_or_else(|| panic!("expected Completed, got {event}"))
}

// ---------------------------------------------------------------- recording server

/// Localhost server answering `200 text/plain` with the request path as body;
/// keeps the path of every request it received.
pub(crate) struct Server {
    pub base: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&hits);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { return };
                let store = Arc::clone(&store);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    let mut got = Vec::new();
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        }
                    }
                    let head = String::from_utf8_lossy(&got).to_string();
                    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                    store.lock().unwrap().push(path.clone());
                    let out = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                        path.len()
                    );
                    let _ = s.write_all(out.as_bytes());
                });
            }
        });
        Server { base, hits }
    }

    pub fn paths(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }
}

/// A workspace whose request is `{{base}}/{{who}}` with globals `base` (the
/// server) and `who=global`.
pub(crate) fn templated_workspace(w: &Window, srv: &Server, url: &str) -> Ws {
    let ws = workspace(w, url);
    set_globals(w, json!([var("base", &srv.base), var("who", "global")]));
    ws
}

/// Registers `store` for the payloads of `event` on `w`; returns once the listener is
/// live. Tauri queues a `listen` that meets an emit in progress on another thread and
/// registers it only after a later emit that reaches some Rust listener; the app's
/// background emits (`console://changed`, …) reach none, so a plain `listen` can stay
/// unregistered forever. Each attempt is probed and replaced until one is live; probes
/// never reach `store`.
pub fn listen_live(w: &Window, event: &str, store: impl Fn(Value) + Send + Sync + 'static) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::{Emitter, EventTarget, Listener};

    const PROBE: &str = "acceptance://probe";
    let store = Arc::new(store);
    let target = EventTarget::webview_window(w.label());
    loop {
        let active = Arc::new(AtomicBool::new(true));
        let armed = Arc::new(AtomicBool::new(false));
        let (live, hit, sink) = (Arc::clone(&active), Arc::clone(&armed), Arc::clone(&store));
        let id = w.listen(event.to_owned(), move |e| {
            if !live.load(Ordering::SeqCst) {
                return;
            }
            let v: Value = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
            if v == PROBE {
                hit.store(true, Ordering::SeqCst);
            } else {
                sink(v);
            }
        });
        for _ in 0..10 {
            w.emit_to(target.clone(), event, PROBE).unwrap();
            if armed.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        active.store(false, Ordering::SeqCst);
        w.unlisten(id);
    }
}
