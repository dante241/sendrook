#![cfg(feature = "acceptance")]
//! Acceptance suite for the desktop-pro phase, black-box through the Tauri
//! adapter (`sendrook_app::build_app` on `MockRuntime`, real engine, localhost
//! HTTP server) and, where the behaviour lives below the adapter, through the
//! engine's public API (`EngineShared`, `WorkspaceRegistry`, `Engine`).
//! Tests are named after the behaviour they prove; the clause map lives in the
//! phase plan directory.
#![allow(clippy::disallowed_methods)]

mod console;
mod contract;
mod examples;
mod sessions;
mod settings;
mod transform;
mod windows;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Emitter, EventTarget, Listener, Manager, WebviewWindow};

pub(crate) type Window = WebviewWindow<MockRuntime>;

pub(crate) fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub(crate) fn repo_root() -> PathBuf {
    crate_dir().join("../..")
}

/// The app binary doubles as the jq worker (`--sendrook-transform-worker`).
pub(crate) fn worker_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sendrook-app"))
}

pub(crate) fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

// ---------------------------------------------------------------- app harness

pub(crate) struct Harness {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    pub data: PathBuf,
    _owned: Option<tempfile::TempDir>,
}

/// The app's state outlives the `App` (windows keep it alive), as in a quitting app:
/// the app's exit cleanup deletes the spilled bodies it still keeps.
impl Drop for Harness {
    fn drop(&mut self) {
        sendrook_app::on_exit(self.app.handle());
    }
}

pub(crate) fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_at(dir.path());
    h._owned = Some(dir);
    h
}

/// App over an existing data dir (a "restart" reuses the same directory).
pub(crate) fn harness_at(data: &Path) -> Harness {
    let app = sendrook_app::build_app(
        mock_builder(),
        sendrook_app::AppOptions {
            data_dir: data.to_path_buf(),
            transform_worker: Some(worker_exe()),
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
        data: data.to_path_buf(),
        _owned: None,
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

/// Error code of a call expected to fail.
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

    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    /// The window `label` created by the app (`window_open`/`window_detach`).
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
        self.dir.path().join(rel)
    }
}

/// Creates the workspace from window `w` (which becomes bound to it) with the request pointing at `url`.
pub(crate) fn workspace(w: &Window, url: &str) -> Ws {
    let dir = create_workspace(w, "Acceptance");
    let collection = create(w, json!("Workspace"), "Collection", "Users");
    let request = create(
        w,
        json!({ "Collection": collection }),
        "Request",
        "List users",
    );
    set_url(w, &request, url);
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

pub(crate) fn set_url(w: &Window, id: &str, url: &str) {
    ok(
        w,
        "request_edit",
        json!({ "id": id, "edit": { "Url": url } }),
    );
}

pub(crate) fn set_headers(w: &Window, id: &str, headers: &[(&str, &str)]) {
    let rows: Vec<Value> = headers
        .iter()
        .map(|(k, v)| json!({ "key": k, "value": v, "enabled": true }))
        .collect();
    ok(
        w,
        "request_edit",
        json!({ "id": id, "edit": { "Headers": rows } }),
    );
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

// ---------------------------------------------------------------- events

#[derive(Clone, Default)]
pub(crate) struct Events(Arc<Mutex<Vec<Value>>>);

/// Payload `on_window` emits to check its listener is live; never stored.
const PROBE: &str = "acceptance://probe";

impl Events {
    /// Stores every event except probes while `active`; a probe sets `armed`.
    fn sink(
        &self,
        active: Arc<AtomicBool>,
        armed: Arc<AtomicBool>,
    ) -> impl Fn(tauri::Event) + Send + 'static {
        let store = Arc::clone(&self.0);
        move |e| {
            if !active.load(Ordering::SeqCst) {
                return;
            }
            let v: Value = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
            if v == PROBE {
                armed.store(true, Ordering::SeqCst);
            } else {
                store.lock().unwrap().push(v);
            }
        }
    }

    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// Waits until at least `n` events arrived; returns them all.
    pub fn wait(&self, n: usize, timeout: Duration) -> Vec<Value> {
        wait_for(timeout, || (self.len() >= n).then(|| self.all()));
        self.all()
    }
}

/// Events delivered to listeners of window `w` (targeted at it, or global), from the
/// moment this returns. Tauri queues a `listen` that meets an emit in progress on another
/// thread and registers it only after a later emit that reaches some Rust listener; the
/// app's background emits (`console://changed`, …) have none, so a plain `listen` can stay
/// unregistered forever. Each attempt is probed and replaced until one is live.
pub(crate) fn on_window(w: &Window, event: &str) -> Events {
    let ev = Events::default();
    let target = EventTarget::webview_window(w.label());
    loop {
        let (active, armed) = (Arc::new(AtomicBool::new(true)), Arc::default());
        let id = w.listen(
            event.to_string(),
            ev.sink(Arc::clone(&active), Arc::clone(&armed)),
        );
        for _ in 0..10 {
            w.emit_to(target.clone(), event, PROBE).unwrap();
            if armed.load(Ordering::SeqCst) {
                return ev;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        active.store(false, Ordering::SeqCst);
        w.unlisten(id);
    }
}

fn is_terminal(v: &Value) -> bool {
    !matches!(v, Value::String(s) if s == "Started")
}

/// Sends request `id` in `tab` from `w`; returns the terminal `ResponseEvent`.
pub(crate) fn send(w: &Window, tab: &str, id: &str) -> Value {
    let ev = start_send(w, tab, id);
    wait_terminal(&ev, Duration::from_secs(60))
}

/// Starts a send without waiting; returns the tab's event stream as seen by `w`.
pub(crate) fn start_send(w: &Window, tab: &str, id: &str) -> Events {
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false }),
    );
    ev
}

pub(crate) fn wait_terminal(ev: &Events, timeout: Duration) -> Value {
    wait_for(timeout, || ev.all().into_iter().find(is_terminal))
        .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()))
}

/// The `ResponseView` of a `Completed` event.
pub(crate) fn completed(event: &Value) -> Value {
    event
        .get("Completed")
        .cloned()
        .unwrap_or_else(|| panic!("expected Completed, got {event}"))
}

/// Sends `url` through the workspace request in a fresh-or-given tab; returns the view.
pub(crate) fn send_url(w: &Window, request: &str, tab: &str, url: &str) -> Value {
    set_url(w, request, url);
    completed(&send(w, tab, request))
}

// ---------------------------------------------------------------- localhost server

pub(crate) struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl Reply {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    pub fn json(body: impl Into<Vec<u8>>) -> Reply {
        Reply::new(200, "application/json", body)
    }

    pub fn header(mut self, k: &str, v: &str) -> Reply {
        self.headers.push((k.into(), v.into()));
        self
    }

    pub fn delayed(mut self, d: Duration) -> Reply {
        self.delay = d;
        self
    }
}

/// Held by every test that runs jq, so worker counts see only their own children.
pub(crate) static WORKER_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn worker_lock() -> std::sync::MutexGuard<'static, ()> {
    WORKER_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Status",
    }
}

/// Serves `route(path_and_query)` on 127.0.0.1; returns `http://127.0.0.1:<port>`.
pub(crate) fn serve(route: impl Fn(&str) -> Reply + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let route = Arc::new(route);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let route = Arc::clone(&route);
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
                let reply = route(&path);
                if !reply.delay.is_zero() {
                    std::thread::sleep(reply.delay);
                }
                let mut out = format!("HTTP/1.1 {} {}\r\n", reply.status, reason(reply.status));
                for (k, v) in &reply.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.body.len()
                ));
                let _ = s.write_all(out.as_bytes());
                let _ = s.write_all(&reply.body);
            });
        }
    });
    base
}

/// A localhost URL nothing listens on (connection refused).
pub(crate) fn closed_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}")
}

// ---------------------------------------------------------------- worker processes

/// Child processes of this test process running the transform worker (macOS/Linux).
pub(crate) fn worker_children() -> usize {
    let out = Command::new("ps")
        .args(["-A", "-o", "ppid=,pid=,command="])
        .output()
        .unwrap();
    let me = std::process::id();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| {
            l.split_whitespace()
                .next()
                .and_then(|p| p.parse::<u32>().ok())
                == Some(me)
                && l.contains("--sendrook-transform-worker")
        })
        .count()
}
