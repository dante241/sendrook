#![cfg(feature = "acceptance")]
//! Phase M3B (auth-net) acceptance suite for the desktop adapter, black-box
//! through `sendrook_app::build_app` on `MockRuntime` (real engine, localhost
//! servers recording every request, temp workspaces and data dir) plus static
//! checks of the IPC contract. Tests are named after the acceptance clause code.
//!
//! The app's engine gets in-memory secret stores here (`AppOptions::secret_stores`),
//! but there is no seam to stop `auth_oauth2_authorize` from opening
//! `authorize_url`/`verification_uri` in the system browser. So these tests never
//! call an IPC path that opens a browser; that part and the secret-store paths live in the engine
//! suite (`crates/engine/tests/acceptance_m3b/`, `MemoryStore`, loopback driven
//! by HTTP GET) — see "Not covered here" below.
//!
//! Clause → tests:
//! - AC-22.c → `ac22_c_every_new_command_is_registered_bound_permitted_and_thin`,
//!   `ac22_c_item_config_set_binding_takes_auth`,
//!   `ac22_c_bindings_export_the_new_types` (contract.rs)
//! - AC-15.a → `ac15_a_cookie_list_has_session_and_persistent_cookies` (cookies.rs)
//! - AC-15.b → `ac15_b_persistent_cookies_saved_in_data_dir_not_in_workspace`
//! - AC-15.d → `ac15_d_cookie_set_delete_clear_over_ipc_drive_the_wire`
//! - AC-15.e → `ac15_e_stale_revision_is_rejected_and_jar_unchanged`
//! - AC-15.f → `ac15_f_cookies_changed_reaches_only_windows_of_that_workspace`,
//!   `ac15_f_every_cookie_command_bumps_revision_and_emits`
//! - AC-10.c (IPC) → `ac10_c_request_inherited_auth_names_collection_owner`,
//!   `ac10_c_request_inherited_auth_without_owner_is_none` (auth.rs)
//! - AC-10.d / AC-06 (IPC) → `ac10_d_item_config_set_with_auth_round_trips_and_is_sent`
//! - AC-10.b (IPC) → `ac10_b_request_edit_auth_reaches_the_wire`
//! - AC-09.h (IPC) → `ac09_h_unknown_flow_is_flow_unknown_for_wait_and_cancel`
//! - AC-09.f + `auth://<flow_id>` event → `ac09_f_failed_password_flow_emits_auth_event_to_calling_window_only`
//! - AC-09.i (IPC) → `ac09_i_non_loopback_callback_is_unsupported`
//! - AC-10 (IPC, sign-in link scheme) → `ac10_non_http_sign_in_link_is_invalid_link`
//! - AC-02.c (IPC) → `ac02_c_secret_set_on_non_secret_row_is_not_secret` (secrets.rs)
//!
//! Not covered here (no store/opener seam in `AppOptions`; engine suite covers):
//! `secret_set`/`secret_reveal`/`secret_unlock`/`secret_extract` success paths,
//! `auth_oauth2_token_get`/`auth_oauth2_token_clear` (read/delete the store),
//! a successful OAuth2 flow over IPC (writes the token to the store), the
//! authorization-code/device flows over IPC (open the browser).

mod auth;
mod contract;
mod cookies;
mod secrets;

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

pub(crate) const WAIT: Duration = Duration::from_secs(10);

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
    pub data: tempfile::TempDir,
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
    Harness { app, main, data }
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

/// `code` of an IPC error value.
pub(crate) fn code(e: &Value) -> &str {
    e["code"].as_str().unwrap_or_default()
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

    /// Workspace id from `sendrook.yaml`.
    pub fn id(&self) -> String {
        let text = fs::read_to_string(self.root().join("sendrook.yaml")).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix("id:"))
            .map(|v| v.trim().trim_matches('"').to_string())
            .expect("sendrook.yaml has an id")
    }
}

/// Creates the workspace from window `w` (which becomes bound to it) with the
/// request pointing at `url`.
pub(crate) fn workspace(w: &Window, url: &str) -> Ws {
    let dir = create_workspace(w, "Acceptance M3B");
    let collection = create(w, json!("Workspace"), "Collection", "Users");
    let request = create(
        w,
        json!({ "Collection": collection }),
        "Request",
        "List users",
    );
    set_url(w, &request, url);
    Ws {
        dir,
        collection,
        request,
    }
}

pub(crate) fn set_url(w: &Window, request: &str, url: &str) {
    ok(
        w,
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    ok(w, "request_save", json!({ "id": request }));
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

/// Current `vars_revision` of the window's workspace.
pub(crate) fn revision(w: &Window) -> u64 {
    ok(w, "env_list", json!({}))["revision"].as_u64().unwrap()
}

pub(crate) fn var(key: &str, value: &str) -> Value {
    json!({ "key": key, "value": value })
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

/// Sends request `id` in a new tab; returns the terminal `ResponseEvent`.
pub(crate) fn send(w: &Window, id: &str) -> Value {
    let tab = new_id();
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false }),
    );
    wait_for(Duration::from_secs(60), || {
        ev.all().into_iter().find(is_terminal)
    })
    .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()))
}

// ---------------------------------------------------------------- recording server

/// One received request: raw head and body.
#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub head: String,
    pub body: String,
}

impl Hit {
    pub fn path(&self) -> String {
        self.head
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_string()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|line| {
            let (k, v) = line.trim_end_matches('\r').split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    }
}

/// `(status line, extra header lines, content type, body)` of a reply.
pub(crate) type Reply = (&'static str, Vec<String>, &'static str, String);

/// Localhost HTTP/1.1 server answering every request with `reply(&hit)`
/// (after `delay`) and recording it.
pub(crate) struct Server {
    pub base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    /// `200 text/plain` with the request path as body.
    pub fn start() -> Server {
        Server::with(Duration::ZERO, |hit| {
            ("200 OK", vec![], "text/plain", hit.path())
        })
    }

    pub fn with(delay: Duration, reply: impl Fn(&Hit) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let store = Arc::clone(&hits);
        let reply = Arc::new(reply);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { return };
                let store = Arc::clone(&store);
                let reply = Arc::clone(&reply);
                std::thread::spawn(move || {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                    let Some(hit) = read_request(&mut s) else {
                        return;
                    };
                    store.lock().unwrap().push(hit.clone());
                    std::thread::sleep(delay);
                    let (status, headers, ctype, body) = reply(&hit);
                    let mut out = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n",
                        body.len()
                    );
                    for h in headers {
                        out.push_str(&h);
                        out.push_str("\r\n");
                    }
                    out.push_str("\r\n");
                    out.push_str(&body);
                    let _ = s.write_all(out.as_bytes());
                });
            }
        });
        Server { base, hits }
    }

    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }
}

fn read_request(s: &mut impl Read) -> Option<Hit> {
    let mut buf = [0u8; 8192];
    let mut got = Vec::new();
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    };
    let head = String::from_utf8_lossy(&got[..end]).to_string();
    let probe = Hit {
        head: head.clone(),
        body: String::new(),
    };
    let len: usize = probe
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = got[end..].to_vec();
    while body.len() < len {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&buf[..n]),
        }
    }
    Some(Hit {
        head,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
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
