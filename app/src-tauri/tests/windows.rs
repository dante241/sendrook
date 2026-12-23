//! Several windows over one app, through the Tauri adapter on `MockRuntime` with the
//! real capabilities (`generate_context!`) and a real engine: Rust-created windows,
//! per-window bootstrap and engine binding, tab ownership, targeted events, tab
//! detach transfers, close handling, per-window local state, settings broadcast and
//! the link opener. Tests are named after the clause they prove.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Listener, Manager, WebviewWindow};

type Window = WebviewWindow<MockRuntime>;

#[path = "windows_support/apidesign.rs"]
mod apidesign;
#[path = "windows_support/runner.rs"]
mod runner;

// ---------------------------------------------------------------- M4R: settings window

/// `(key, value)` pairs of the query of window `w`'s URL.
fn query_of(w: &Window) -> Vec<(String, String)> {
    w.url()
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn ac24_a_window_open_settings_opens_one_settings_window() {
    let h = harness();
    let before = h.app.webview_windows().len();
    let first = h.ok("window_open_settings", json!({ "section": null }));
    assert_eq!(first, Value::Null);
    let settings = h.window("settings");
    let url = settings.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(query_of(&settings), pairs(&[("view", "settings")]));
    assert_eq!(h.app.webview_windows().len(), before + 1);

    let second = h.ok("window_open_settings", json!({ "section": null }));
    assert_eq!(second, Value::Null);
    assert_eq!(
        h.app.webview_windows().len(),
        before + 1,
        "a second call focuses the open window"
    );
}

#[test]
fn ac24_a_window_open_settings_opens_on_the_given_section() {
    let h = harness();
    h.ok("window_open_settings", json!({ "section": "shortcuts" }));
    assert_eq!(
        query_of(&h.window("settings")),
        pairs(&[("view", "settings"), ("section", "shortcuts")])
    );
}

#[test]
fn ac24_a_an_open_settings_window_switches_to_the_requested_section() {
    let h = harness();
    h.ok("window_open_settings", json!({ "section": null }));
    let settings = h.window("settings");
    let shown = on_window(&settings, "settings://section");
    let elsewhere = on_window(&h.main, "settings://section");
    let before = h.app.webview_windows().len();

    h.ok("window_open_settings", json!({ "section": null }));
    h.ok("window_open_settings", json!({ "section": "shortcuts" }));

    assert_eq!(h.app.webview_windows().len(), before, "no second window");
    assert_eq!(
        shown.wait(1, Duration::from_secs(5)),
        vec![json!({ "section": "shortcuts" })],
        "a null section only focuses"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(shown.len(), 1);
    assert!(elsewhere.all().is_empty(), "only the settings window");
}

#[test]
fn ac24_a_the_settings_window_is_granted_only_the_settings_commands() {
    let h = harness();
    h.ok("window_open_settings", json!({ "section": null }));
    let settings = h.window("settings");
    assert_eq!(
        ok(&settings, "settings_get", json!({})),
        h.ok("settings_get", json!({}))
    );
    for (cmd, args) in [
        ("secret_reveal", json!({ "scope": "Global", "key": "k" })),
        ("cookies_export", json!({ "path": "/tmp/x" })),
        ("workspaces_list", json!({})),
        ("window_open_settings", json!({ "section": null })),
    ] {
        let e = invoke(&settings, cmd, args).unwrap_err();
        assert!(
            e.as_str().is_some_and(|s| s.contains("not allowed")),
            "{cmd}: {e}"
        );
    }
}

// ---------------------------------------------------------------- M4R: delete receipts

fn env_snapshot(w: &Window) -> Value {
    ok(w, "env_list", json!({}))
}

#[test]
fn ac08_h_env_delete_returns_its_receipt_and_env_restore_brings_the_env_back() {
    let h = harness();
    let _ws = workspace(&h.main, "http://127.0.0.1:9/");
    let r = env_snapshot(&h.main)["revision"].clone();
    let created = h.ok(
        "env_create",
        json!({ "name": "Dev", "expectedRevision": r }),
    );
    let id = created["environments"][0]["id"].clone();
    let selected = h.ok("env_select", json!({ "id": id }));
    assert_eq!(selected["active"], id);

    let receipt = h.ok(
        "env_delete",
        json!({ "id": id, "expectedRevision": selected["revision"] }),
    );
    assert!(
        receipt["snapshot"]["environments"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{receipt}"
    );
    assert!(!receipt["undo"].is_null(), "{receipt}");
    assert_eq!(receipt["warnings"], json!([]), "{receipt}");

    let restored = h.ok("env_restore", json!({ "undo": receipt["undo"] }));
    assert_eq!(restored["environments"][0]["id"], id, "{restored}");
    assert_eq!(restored["active"], id, "{restored}");
}

#[test]
fn ac08_h_example_delete_returns_its_receipt_and_example_restore_brings_it_back() {
    let t = two_windows();
    let done = send(&t.h.main, &new_id(), &t.ws.request);
    let saved = ok(
        &t.h.main,
        "example_save",
        json!({
            "requestId": t.ws.request,
            "source": { "type": "snapshot", "id": done["Completed"]["snapshot_id"] },
            "name": "Ok",
            "keepSensitive": false
        }),
    );
    let example = saved["summary"]["id"].clone();
    let list = |w: &Window| ok(w, "example_list", json!({ "requestId": t.ws.request }));

    let receipt = ok(&t.h.main, "example_delete", json!({ "id": example }));
    assert!(!receipt["undo"].is_null(), "{receipt}");
    assert_eq!(receipt["warnings"], json!([]), "{receipt}");
    assert_eq!(list(&t.h.main), json!([]));

    let restored = ok(
        &t.h.main,
        "example_restore",
        json!({ "undo": receipt["undo"] }),
    );
    assert_eq!(restored["id"], example, "{restored}");
    assert_eq!(list(&t.h.main), json!([restored]));
}

/// Sizes and kinds of the two window shapes. MockRuntime ignores sizes, vibrancy and
/// the title bar, so the native look itself is [manual]; the spec is what `build_window`
/// gets.
#[test]
fn ac24_a_window_specs_keep_main_and_size_the_settings_window() {
    use sendrook_app::windows::{WindowKind, WindowSpec};
    let main = WindowSpec::main("workspace-x");
    assert_eq!(main.label, "workspace-x");
    assert_eq!(main.size, (1280.0, 800.0));
    assert_eq!(main.min_size, (800.0, 500.0));
    assert_eq!(main.kind, WindowKind::Main);

    let settings = WindowSpec::settings(None);
    assert_eq!(settings.label, "settings");
    assert_eq!(settings.url, "index.html?view=settings");
    assert_eq!(settings.size, (720.0, 560.0));
    assert_eq!(settings.kind, WindowKind::Settings);
    assert_eq!(
        WindowSpec::settings(Some("network")).url,
        "index.html?view=settings&section=network"
    );
}

#[test]
fn ac30_l_the_workspaces_window_spec_is_shaped_like_main_and_escapes_its_path() {
    use sendrook_app::windows::{WindowKind, WindowSpec};
    let spec = WindowSpec::workspaces(None);
    assert_eq!(spec.label, "workspaces");
    assert_eq!(spec.url, "index.html?view=workspaces");
    assert_eq!(spec.size, (880.0, 620.0));
    assert_eq!(spec.min_size, (720.0, 480.0));
    assert_eq!(spec.kind, WindowKind::Workspaces);
    assert_eq!(spec.traffic_light, WindowSpec::main("x").traffic_light);
    assert_eq!(
        WindowSpec::workspaces(Some("/w/a b&c=é~(x)")).url,
        "index.html?view=workspaces&path=%2Fw%2Fa%20b%26c%3D%C3%A9~(x)"
    );
}

// ---------------------------------------------------------------- app harness

struct Harness {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    _data: tempfile::TempDir,
}

fn build(
    builder: tauri::Builder<MockRuntime>,
    data: &Path,
) -> sendrook_app::ReleaseOnDrop<MockRuntime> {
    sendrook_app::build_app(
        builder,
        sendrook_app::AppOptions {
            data_dir: data.to_path_buf(),
            transform_worker: None,
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        },
    )
    .build(crate::context())
    .map(sendrook_app::ReleaseOnDrop)
    .unwrap()
}

/// The app with its `main` window (setup only runs inside `App::run`, so the test
/// creates it like the config would).
fn harness() -> Harness {
    harness_with(mock_builder())
}

/// [`harness`] over `builder` (extra plugins a test needs).
fn harness_with(builder: tauri::Builder<MockRuntime>) -> Harness {
    let data = tempfile::tempdir().unwrap();
    let app = build(builder, data.path());
    let main = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
        .build()
        .unwrap();
    Harness {
        app,
        main,
        _data: data,
    }
}

impl Harness {
    fn ok(&self, cmd: &str, args: Value) -> Value {
        ok(&self.main, cmd, args)
    }

    fn window(&self, label: &str) -> Window {
        window_of(self.app.handle(), label)
    }

    fn open_request_window(&self, from: &Window, request: &str) -> Window {
        open_window(
            self.app.handle(),
            from,
            json!({ "type": "request", "request_id": request }),
        )
    }

    fn open_workspace_window(&self, from: &Window, path: &Path) -> Window {
        open_window(
            self.app.handle(),
            from,
            json!({ "type": "workspace", "path": path }),
        )
    }
}

fn window_of(app: &AppHandle<MockRuntime>, label: &str) -> Window {
    wait_for(Duration::from_secs(5), || app.get_webview_window(label))
        .unwrap_or_else(|| panic!("window {label} was not created"))
}

fn open_window(app: &AppHandle<MockRuntime>, from: &Window, target: Value) -> Window {
    let receipt = ok(from, "window_open", json!({ "target": target }));
    window_of(app, receipt["label"].as_str().unwrap())
}

#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";

/// Invokes `cmd` as webview `w` would; `Err` is the IPC error value.
fn invoke(w: &Window, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: LOCAL_ORIGIN.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

fn ok(w: &Window, cmd: &str, args: Value) -> Value {
    invoke(w, cmd, args).unwrap_or_else(|e| panic!("{cmd} from {} failed: {e}", w.label()))
}

/// The error of a call expected to fail.
fn err(w: &Window, cmd: &str, args: Value) -> Value {
    match invoke(w, cmd, args) {
        Ok(v) => panic!("{cmd} from {} unexpectedly succeeded with {v}", w.label()),
        Err(e) => e,
    }
}

fn wait_for<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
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

fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
}

/// `^workspace-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_window_label(label: &str) -> bool {
    label.strip_prefix("workspace-").is_some_and(is_ulid)
}

// ---------------------------------------------------------------- workspace fixtures

/// A workspace with collection `Users` holding request `List users`.
struct Ws {
    dir: WsDir,
    request: String,
}

/// A workspace folder `workspace_create` made inside a temporary parent (removed with it).
struct WsDir {
    _parent: tempfile::TempDir,
    root: PathBuf,
}

impl WsDir {
    fn path(&self) -> &Path {
        &self.root
    }
}

impl Ws {
    fn root(&self) -> PathBuf {
        dunce::canonicalize(self.dir.path()).unwrap()
    }

    fn local_yaml(&self) -> String {
        fs::read_to_string(self.dir.path().join(".sendrook/local.yaml")).unwrap_or_default()
    }

    /// The `windows` map of `local.yaml` (`window_key` → that window's state).
    fn local_windows(&self) -> serde_json::Map<String, Value> {
        let tree: Value = sendrook_model::from_yaml(&self.local_yaml()).unwrap();
        tree["windows"].as_object().cloned().unwrap_or_default()
    }
}

/// Creates the workspace from window `w` (which becomes bound to it), its request
/// pointing at `url`.
fn workspace(w: &Window, url: &str) -> Ws {
    let parent = tempfile::tempdir().unwrap();
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent.path(), "name": "Windows", "template": "Empty", "git": false, "gitignore": false }),
    );
    let dir = WsDir {
        root: parent.path().join("Windows"),
        _parent: parent,
    };
    let collection = create(w, json!("Workspace"), "Collection", "Users");
    let request = create(
        w,
        json!({ "Collection": collection }),
        "Request",
        "List users",
    );
    set_url(w, &request, url);
    ok(w, "request_save", json!({ "id": request }));
    Ws { dir, request }
}

fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_owned()
}

fn set_url(w: &Window, id: &str, url: &str) {
    ok(
        w,
        "request_edit",
        json!({ "id": id, "edit": { "Url": url } }),
    );
}

fn local_state(tab: &str, request: &str) -> Value {
    json!({
        "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
        "active_tab": tab,
        "secondary_tab": null,
        "focused_pane": "primary"
    })
}

fn text_page(w: &Window, tab: &str) -> Result<Value, Value> {
    invoke(
        w,
        "response_text",
        json!({ "tabId": tab, "mode": "Raw", "start": 0, "count": 10 }),
    )
}

fn tree_root(w: &Window) -> PathBuf {
    let tree = ok(w, "workspace_tree", json!({}));
    dunce::canonicalize(PathBuf::from(tree["root"].as_str().unwrap())).unwrap()
}

// ---------------------------------------------------------------- events

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// Waits until at least `n` events arrived; returns them all.
    fn wait(&self, n: usize, timeout: Duration) -> Vec<Value> {
        wait_for(timeout, || (self.len() >= n).then(|| self.all()));
        self.all()
    }
}

/// Events delivered to the listeners of window `w` (targeted at it, or global).
fn on_window(w: &Window, event: &str) -> Events {
    let ev = Events::default();
    let store = Arc::clone(&ev.0);
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    ev
}

fn is_terminal(v: &Value) -> bool {
    !matches!(v, Value::String(s) if s == "Started")
}

/// Starts a send of request `id` in `tab` from `w`; returns the tab's events seen by `w`.
fn start_send(w: &Window, tab: &str, id: &str) -> Events {
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false }),
    );
    ev
}

fn wait_terminal(ev: &Events) -> Value {
    wait_for(Duration::from_secs(30), || {
        ev.all().into_iter().find(is_terminal)
    })
    .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()))
}

/// Sends and returns the terminal `ResponseEvent`.
fn send(w: &Window, tab: &str, id: &str) -> Value {
    wait_terminal(&start_send(w, tab, id))
}

// ---------------------------------------------------------------- localhost server

/// Serves `/slow` after 2 s and anything else at once, on 127.0.0.1.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut got = Vec::new();
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                if String::from_utf8_lossy(&got).starts_with("GET /slow") {
                    std::thread::sleep(Duration::from_secs(2));
                }
                let body = br#"{"ok":true}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body);
            });
        }
    });
    base
}

/// Main bound to a workspace whose request hits the local server, and a second
/// window opened on that request.
struct Two {
    h: Harness,
    ws: Ws,
    w2: Window,
    base: String,
}

fn two_windows() -> Two {
    two_windows_with(mock_builder())
}

fn two_windows_with(builder: tauri::Builder<MockRuntime>) -> Two {
    let base = serve();
    let h = harness_with(builder);
    let ws = workspace(&h.main, &format!("{base}/ok"));
    let w2 = h.open_request_window(&h.main, &ws.request);
    Two { h, ws, w2, base }
}

// ---------------------------------------------------------------- AC-04.c

#[test]
fn ac04_c_settings_set_broadcasts_the_new_snapshot_to_every_window() {
    let t = two_windows();
    let before = t.h.ok("settings_get", json!({}));
    let revision = before["revision"].as_u64().unwrap();
    let on_main = on_window(&t.h.main, "settings://changed");
    let on_w2 = on_window(&t.w2, "settings://changed");

    let mut settings = before["settings"].clone();
    settings["editor_font_size"] = json!(17);
    let snapshot = ok(
        &t.w2,
        "settings_set",
        json!({ "settings": settings, "expectedRevision": revision }),
    );
    assert_eq!(snapshot["revision"], json!(revision + 1));
    assert_eq!(snapshot["settings"]["editor_font_size"], json!(17));
    for (name, ev) in [("main", &on_main), ("w2", &on_w2)] {
        let got = ev.wait(1, Duration::from_secs(5));
        assert_eq!(got.first(), Some(&snapshot), "{name} got {got:?}");
    }
}

// ---------------------------------------------------------------- AC-13.j

#[test]
fn ac13_j_the_window_that_opens_an_example_owns_its_view() {
    let t = two_windows();
    let done = send(&t.h.main, &new_id(), &t.ws.request);
    let snapshot = done["Completed"]["snapshot_id"].clone();
    let saved = ok(
        &t.h.main,
        "example_save",
        json!({
            "requestId": t.ws.request,
            "source": { "type": "snapshot", "id": snapshot },
            "name": "Ok",
            "keepSensitive": false
        }),
    );
    let example = saved["summary"]["id"].clone();

    let view = new_id();
    ok(
        &t.w2,
        "example_open",
        json!({ "viewId": view, "id": example }),
    );
    assert!(text_page(&t.w2, &view).is_ok(), "the opener reads its view");
    assert_eq!(
        text_page(&t.h.main, &view).unwrap_err()["code"],
        "window.tab_not_owned"
    );
}

// ---------------------------------------------------------------- AC-16.f

#[test]
fn ac16_f_only_http_and_https_links_are_accepted() {
    let h = harness();
    for url in [
        "javascript:x",
        "file:///etc/passwd",
        "mailto:someone@example.com",
        "not a url",
    ] {
        let e = err(&h.main, "app_open_link", json!({ "url": url }));
        assert_eq!(e["code"], "app.invalid_link", "{url}");
    }
}

#[test]
fn ac16_f_webviews_navigate_only_to_the_apps_own_pages() {
    use sendrook_app::windows::{APP_ORIGIN, navigation_allowed};
    let url = |s: &str| tauri::Url::parse(s).unwrap();
    let (scheme, host) = APP_ORIGIN;
    let app = format!("{scheme}://{host}");
    let dev = url("http://localhost:5173");

    for allowed in [
        format!("{app}/"),
        format!("{app}/index.html#x"),
        format!("blob:{app}/1"),
    ] {
        assert!(navigation_allowed(&url(&allowed), None), "{allowed}");
    }
    for allowed in [
        "http://localhost:5173/",
        "http://localhost:5173/src/x.ts",
        "blob:http://localhost:5173/1",
    ] {
        assert!(navigation_allowed(&url(allowed), Some(&dev)), "{allowed}");
    }
    // The HTML preview frame (`<iframe srcdoc>`) and an empty frame load nothing remote.
    for allowed in ["about:srcdoc", "about:blank"] {
        assert!(navigation_allowed(&url(allowed), None), "{allowed}");
        assert!(navigation_allowed(&url(allowed), Some(&dev)), "{allowed}");
    }
    let denied = [
        "https://evil.example/".to_owned(),
        "http://evil.example/".to_owned(),
        "file:///etc/passwd".to_owned(),
        "data:text/html,<h1>x</h1>".to_owned(),
        "javascript:alert(1)".to_owned(),
        "about:config".to_owned(),
        "about:srcdocx".to_owned(),
        "blob:https://evil.example/1".to_owned(),
        "http://localhost:5174/".to_owned(),
        "https://localhost:5173/".to_owned(),
        "http://127.0.0.1:5173/".to_owned(),
        format!("{app}:8080/"),
    ];
    for denied in denied {
        assert!(!navigation_allowed(&url(&denied), None), "{denied}");
        assert!(!navigation_allowed(&url(&denied), Some(&dev)), "{denied}");
    }
    assert!(
        !navigation_allowed(&url(&format!("{app}/")), Some(&dev)),
        "in dev only the dev server"
    );
}

// ---------------------------------------------------------------- AC-26

#[test]
fn ac26_a_window_open_creates_a_window_with_a_server_label() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let receipt = h.ok(
        "window_open",
        json!({ "target": { "type": "workspace", "path": ws.dir.path() } }),
    );
    let label = receipt["label"].as_str().unwrap();
    assert!(is_window_label(label), "{label}");
    assert_eq!(h.window(label).label(), label);

    let second = h.ok(
        "window_open",
        json!({ "target": { "type": "workspace", "path": ws.dir.path() } }),
    );
    assert_ne!(second["label"], receipt["label"], "labels are fresh");

    // MockRuntime ignores the builder's size/visibility and reports every window as
    // visible with a 0x0 size: min 800x500 and `visible: false` are [manual] (D50).
}

#[test]
fn ac26_b_request_windows_join_the_callers_engine_with_one_tab() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let w2 = h.open_request_window(&h.main, &ws.request);
    let boot = ok(&w2, "window_bootstrap", json!({}));
    let tabs = boot["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 1, "{boot}");
    assert_eq!(tabs[0]["request_id"], json!(ws.request));
    assert_eq!(tree_root(&w2), ws.root());
    assert_eq!(
        ok(&w2, "request_get", json!({ "id": ws.request }))["request"]["id"],
        json!(ws.request)
    );

    let e = err(
        &h.main,
        "window_open",
        json!({ "target": { "type": "request", "request_id": new_id() } }),
    );
    assert_eq!(e["code"], "engine.not_found");
}

#[test]
fn ac26_c_bootstrap_describes_the_calling_window() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let main = h.ok("window_bootstrap", json!({}));
    assert_eq!(main["label"], "main");
    assert_eq!(main["window_key"], "main");
    assert_eq!(main["settings"], h.ok("settings_get", json!({})));
    let main_root = PathBuf::from(main["workspace"].as_str().unwrap());
    assert_eq!(dunce::canonicalize(main_root).unwrap(), ws.root());

    let w2 = h.open_workspace_window(&h.main, ws.dir.path());
    let boot = ok(&w2, "window_bootstrap", json!({}));
    assert_eq!(boot["label"], json!(w2.label()));
    let key = boot["window_key"].as_str().unwrap();
    assert!(key.strip_prefix("w-").is_some_and(is_ulid), "{key}");
    let root = PathBuf::from(boot["workspace"].as_str().unwrap());
    assert_eq!(dunce::canonicalize(root).unwrap(), ws.root());
    for field in ["tabs", "active_tab", "secondary_tab", "settings"] {
        assert!(boot.get(field).is_some(), "{field} missing: {boot}");
    }
}

#[test]
fn ac26_f_commands_from_webviews_outside_the_allowlist_are_rejected() {
    let h = harness();
    let evil = tauri::WebviewWindowBuilder::new(&*h.app, "evil", Default::default())
        .build()
        .unwrap();
    for cmd in ["settings_get", "window_bootstrap", "workspace_tree"] {
        assert!(invoke(&evil, cmd, json!({})).is_err(), "{cmd}");
    }
    assert!(invoke(&h.main, "settings_get", json!({})).is_ok());
}

// ---------------------------------------------------------------- AC-27

#[test]
fn ac27_b_response_events_reach_only_the_sending_window() {
    let t = two_windows();
    let tab = new_id();
    let on_w2 = on_window(&t.w2, &format!("response://{tab}"));
    let done = send(&t.h.main, &tab, &t.ws.request);
    assert!(done.get("Completed").is_some(), "{done}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(on_w2.len(), 0, "w2 received {:?}", on_w2.all());
}

#[test]
fn ac27_c_other_windows_cannot_cancel_read_or_close_a_foreign_tab() {
    let t = two_windows();
    let tab = new_id();
    send(&t.h.main, &tab, &t.ws.request);
    for (cmd, args) in [
        ("request_cancel", json!({ "tabId": tab })),
        (
            "response_text",
            json!({ "tabId": tab, "mode": "Raw", "start": 0, "count": 10 }),
        ),
        ("response_close", json!({ "tabId": tab })),
    ] {
        assert_eq!(
            err(&t.w2, cmd, args)["code"],
            "window.tab_not_owned",
            "{cmd}"
        );
    }
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "the owner still reads it"
    );
}

#[test]
fn ac27_d_workspace_events_reach_only_windows_of_that_engine() {
    let h = harness();
    let b = workspace(&h.main, "http://127.0.0.1:9/");
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let on_b = h.open_workspace_window(&h.main, b.dir.path());
    let also_a = h.open_request_window(&h.main, &a.request);
    std::thread::sleep(Duration::from_millis(500));

    let main_ev = on_window(&h.main, "workspace://changed");
    let a_ev = on_window(&also_a, "workspace://changed");
    let b_ev = on_window(&on_b, "workspace://changed");
    let file = PathBuf::from(
        h.ok("item_path", json!({ "id": a.request }))
            .as_str()
            .unwrap(),
    );
    let text = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        text.replace("http://127.0.0.1:9/", "http://127.0.0.1:9/external"),
    )
    .unwrap();

    assert!(!main_ev.wait(1, Duration::from_secs(10)).is_empty());
    assert!(!a_ev.wait(1, Duration::from_secs(10)).is_empty());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(b_ev.len(), 0, "workspace B's window got {:?}", b_ev.all());
}

#[test]
fn ac27_e_one_request_sent_from_two_windows_runs_independently() {
    let t = two_windows();
    set_url(&t.h.main, &t.ws.request, &format!("{}/slow", t.base));
    let (t1, t2) = (new_id(), new_id());
    let ev1 = start_send(&t.h.main, &t1, &t.ws.request);
    let ev2 = start_send(&t.w2, &t2, &t.ws.request);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        ok(&t.h.main, "request_cancel", json!({ "tabId": t1 })),
        json!(true)
    );
    assert_eq!(wait_terminal(&ev1), json!("Cancelled"));
    let done = wait_terminal(&ev2);
    assert_eq!(done["Completed"]["status"], 200, "{done}");
}

#[test]
fn ac27_f_windows_on_one_workspace_share_the_engine_draft() {
    let t = two_windows();
    set_url(&t.h.main, &t.ws.request, "http://draft.example/");
    let seen = ok(&t.w2, "request_get", json!({ "id": t.ws.request }));
    assert_eq!(seen["request"]["url"], "http://draft.example/");
    assert_eq!(seen["dirty"], true);
}

#[test]
fn ac27_g_each_window_keeps_its_own_workspace_binding() {
    let h = harness();
    let c = workspace(&h.main, "http://127.0.0.1:9/");
    let b = workspace(&h.main, "http://127.0.0.1:9/");
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let w2 = h.open_workspace_window(&h.main, b.dir.path());
    assert_eq!(tree_root(&h.main), a.root());
    assert_eq!(tree_root(&w2), b.root());

    h.ok("workspace_open", json!({ "path": c.dir.path() }));
    assert_eq!(tree_root(&h.main), c.root());
    assert_eq!(tree_root(&w2), b.root(), "w2 keeps its binding");
}

#[test]
fn ac27_f_opening_a_live_root_keeps_its_drafts_and_tree() {
    let h = harness();
    let other = workspace(&h.main, "http://127.0.0.1:9/");
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    set_url(&h.main, &a.request, "http://draft.example/");
    let w2 = h.open_workspace_window(&h.main, other.dir.path());

    let snapshot = ok(&w2, "workspace_open", json!({ "path": a.dir.path() }));
    assert_eq!(snapshot["tree"], ok(&h.main, "workspace_tree", json!({})));
    for w in [&h.main, &w2] {
        let seen = ok(w, "request_get", json!({ "id": a.request }));
        assert_eq!(seen["request"]["url"], "http://draft.example/");
        assert_eq!(seen["dirty"], true);
    }
}

#[test]
fn ac27_f_a_window_alone_on_its_root_reopens_it_from_disk() {
    let h = harness();
    let a = workspace(&h.main, "http://127.0.0.1:9/");
    let file = walk(a.dir.path())
        .into_iter()
        .find(|p| fs::read_to_string(p).is_ok_and(|s| s.contains("List users")))
        .expect("the request file");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("List users", "Renamed on disk")).unwrap();

    let snapshot = ok(&h.main, "workspace_open", json!({ "path": a.dir.path() }));
    assert!(
        snapshot["tree"].to_string().contains("Renamed on disk"),
        "{snapshot}"
    );
}

/// Every file under `dir`.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

// ---------------------------------------------------------------- AC-28

/// Main owns `tab` (sent once, listed in its local state).
fn owned_tab(t: &Two) -> (String, Value) {
    let tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&tab, &t.ws.request) }),
    );
    let done = send(&t.h.main, &tab, &t.ws.request);
    let view = done["Completed"].clone();
    assert!(view.is_object(), "{done}");
    (tab, view)
}

#[test]
fn ac28_a_b_detach_hands_the_tab_over_when_the_target_is_ready() {
    let t = two_windows();
    let (tab, view) = owned_tab(&t);
    let detached_main = on_window(&t.h.main, "window://detached");

    // AC-28.a
    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let label = receipt["label"].as_str().unwrap().to_owned();
    assert!(is_window_label(&label), "{receipt}");
    assert!(receipt["transfer_id"].as_str().is_some_and(is_ulid));
    let target = t.h.window(&label);
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "source owns it until ready"
    );
    assert_eq!(
        text_page(&target, &tab).unwrap_err()["code"],
        "window.tab_not_owned"
    );

    // AC-28.b
    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(transfer["tab"]["tab_id"], json!(tab));
    assert_eq!(transfer["tab"]["request_id"], json!(t.ws.request));
    assert_eq!(transfer["response"]["snapshot_id"], view["snapshot_id"]);
    let got = detached_main.wait(1, Duration::from_secs(5));
    assert_eq!(got.first(), Some(&json!({ "tab_id": tab })));
    assert!(text_page(&target, &tab).is_ok(), "the target owns it now");
    assert_eq!(
        text_page(&t.h.main, &tab).unwrap_err()["code"],
        "window.tab_not_owned"
    );
}

#[test]
fn ac28_b_the_target_window_learns_its_transfer_from_bootstrap() {
    let t = two_windows();
    let (tab, _) = owned_tab(&t);
    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let target = t.h.window(receipt["label"].as_str().unwrap());

    let boot = ok(&target, "window_bootstrap", json!({}));
    assert_eq!(boot["transfer_id"], receipt["transfer_id"]);
    assert_eq!(
        t.h.ok("window_bootstrap", json!({}))["transfer_id"],
        json!(null)
    );
    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": boot["transfer_id"] }),
    );
    assert_eq!(transfer["tab"]["tab_id"], json!(tab));
}

/// The target finds its transfer however early its page boots: a bootstrap made
/// while the window is still being built already carries the transfer id.
#[test]
fn ac28_b_a_target_booting_during_its_build_finds_its_transfer() {
    let early: Arc<Mutex<Option<Value>>> = Arc::default();
    let seen = Arc::clone(&early);
    let plugin = tauri::plugin::Builder::<MockRuntime>::new("boot-during-build")
        .on_webview_ready(move |webview| {
            if webview.label() == "main" || seen.lock().unwrap().is_some() {
                return;
            }
            // The page boots on its own thread while the build is still running.
            let (app, label) = (webview.app_handle().clone(), webview.label().to_owned());
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let w = window_of(&app, &label);
                let _ = tx.send(invoke(&w, "window_bootstrap", json!({})));
            });
            let boot = rx
                .recv_timeout(Duration::from_secs(5))
                .map(|b| b.unwrap_or_else(|e| e))
                .unwrap_or_else(|_| json!("no bootstrap during the build"));
            *seen.lock().unwrap() = Some(boot);
        })
        .build();
    let t = two_windows_with(mock_builder().plugin(plugin));
    let (tab, _) = owned_tab(&t);
    // Opening w2 already booted once; only the detach target counts.
    *early.lock().unwrap() = None;

    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let boot = early
        .lock()
        .unwrap()
        .take()
        .expect("the target booted during its build");
    assert_eq!(boot["transfer_id"], receipt["transfer_id"], "{boot}");
}

/// AC-28.a+b end to end at the IPC level, as the UI drives it: detach → the target
/// boots, finds its transfer and calls `window_ready` → it owns the tab with the very
/// same response (nothing was closed on the way: the page it reads is the page the
/// source read), `window://detached` reaches the source only, and the source can no
/// longer read or close the response.
#[test]
fn ac28_b_detach_end_to_end_moves_the_live_response_and_tells_only_the_source() {
    let t = two_windows();
    let (tab, _) = owned_tab(&t);
    let page = text_page(&t.h.main, &tab).unwrap();
    let on_main = on_window(&t.h.main, "window://detached");
    let on_w2 = on_window(&t.w2, "window://detached");

    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let target = t.h.window(receipt["label"].as_str().unwrap());
    let on_target = on_window(&target, "window://detached");
    let boot = ok(&target, "window_bootstrap", json!({}));
    assert_eq!(
        on_main.len(),
        0,
        "nothing is detached before the target is ready"
    );
    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": boot["transfer_id"] }),
    );
    assert_eq!(transfer["tab"]["tab_id"], json!(tab));

    assert_eq!(
        on_main.wait(1, Duration::from_secs(5)),
        vec![json!({ "tab_id": tab })]
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(on_w2.len(), 0, "w2 got {:?}", on_w2.all());
    assert_eq!(on_target.len(), 0, "target got {:?}", on_target.all());

    assert_eq!(
        text_page(&target, &tab).unwrap(),
        page,
        "the response survives"
    );
    for (cmd, args) in [
        (
            "response_text",
            json!({ "tabId": tab, "mode": "Raw", "start": 0, "count": 10 }),
        ),
        ("response_close", json!({ "tabId": tab })),
    ] {
        assert_eq!(
            err(&t.h.main, cmd, args)["code"],
            "window.tab_not_owned",
            "{cmd}"
        );
    }
    assert_eq!(
        err(
            &target,
            "window_ready",
            json!({ "transferId": boot["transfer_id"] })
        )["code"],
        "window.transfer_failed",
        "a transfer completes once"
    );
}

#[test]
fn ac28_c_a_tab_with_a_send_in_flight_cannot_be_detached() {
    let t = two_windows();
    set_url(&t.h.main, &t.ws.request, &format!("{}/slow", t.base));
    let tab = new_id();
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&tab, &t.ws.request) }),
    );
    let ev = start_send(&t.h.main, &tab, &t.ws.request);
    let windows = t.h.app.webview_windows().len();
    let e = err(&t.h.main, "window_detach", json!({ "tabId": tab }));
    assert_eq!(e["code"], "window.transfer_failed");
    assert_eq!(
        t.h.app.webview_windows().len(),
        windows,
        "no window created"
    );
    wait_terminal(&ev);
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "the source still owns it"
    );
}

#[test]
fn ac28_d_transfers_belong_to_their_target_and_expire() {
    let t = two_windows();
    let (tab, _) = owned_tab(&t);
    assert_eq!(
        err(&t.w2, "window_detach", json!({ "tabId": tab }))["code"],
        "window.tab_not_owned"
    );

    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let wrong = err(
        &t.w2,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(wrong["code"], "window.transfer_failed");
    assert!(text_page(&t.h.main, &tab).is_ok());

    let target = t.h.window(receipt["label"].as_str().unwrap());
    // The target's close is not observable: MockRuntime only unregisters a destroyed
    // window from inside `App::run`.
    std::thread::sleep(Duration::from_millis(10_500));
    let late = err(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(late["code"], "window.transfer_expired");
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "the source keeps the tab after expiry"
    );
    assert!(
        invoke(&target, "window_bootstrap", json!({})).is_err(),
        "the expired target is released (its window is destroyed)"
    );
}

#[test]
fn ac28_d_a_target_that_cannot_take_the_tab_over_is_closed() {
    let t = two_windows();
    let (tab, _) = owned_tab(&t);
    set_url(&t.h.main, &t.ws.request, &format!("{}/slow", t.base));
    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let target = t.h.window(receipt["label"].as_str().unwrap());
    let boot = ok(&target, "window_bootstrap", json!({}));
    let ev = start_send(&t.h.main, &tab, &t.ws.request);
    let e = err(
        &target,
        "window_ready",
        json!({ "transferId": boot["transfer_id"] }),
    );
    assert_eq!(e["code"], "window.transfer_failed");
    assert!(
        wait_for(Duration::from_secs(5), || {
            invoke(&target, "window_bootstrap", json!({}))
                .is_err()
                .then_some(())
        })
        .is_some(),
        "the target that failed its handover is released (its window is destroyed)"
    );
    wait_terminal(&ev);
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "the source keeps the tab"
    );
}

/// A target whose `window_ready` comes after the transfer deadline but before the
/// expiry timer runs is closed by `window_ready` itself: the call takes the transfer
/// out, so the timer later finds nothing to expire.
#[test]
fn ac28_d_a_late_ready_that_beats_the_expiry_timer_closes_the_target() {
    use sendrook_app::windows::TRANSFER_TIMEOUT;
    use std::sync::atomic::{AtomicBool, Ordering};
    // While `slow` is set, building a window takes `SLOW`. A detach starts the transfer
    // deadline before building its target and the expiry timer after, so the timer
    // fires `SLOW` after the deadline.
    const SLOW: Duration = Duration::from_secs(2);
    let slow = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&slow);
    let plugin = tauri::plugin::Builder::<MockRuntime>::new("slow-window-build")
        .on_webview_ready(move |_| {
            if flag.load(Ordering::SeqCst) {
                std::thread::sleep(SLOW);
            }
        })
        .build();
    let t = two_windows_with(mock_builder().plugin(plugin));
    let (tab, _) = owned_tab(&t);

    slow.store(true, Ordering::SeqCst);
    let detached_at = Instant::now();
    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    slow.store(false, Ordering::SeqCst);
    assert!(
        detached_at.elapsed() >= SLOW,
        "the target's build was slowed down"
    );
    let target = t.h.window(receipt["label"].as_str().unwrap());

    // Half of `SLOW` past the deadline, half of it before the expiry timer.
    let late = detached_at + TRANSFER_TIMEOUT + SLOW / 2;
    std::thread::sleep(late.saturating_duration_since(Instant::now()));
    let e = err(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(e["code"], "window.transfer_expired");
    assert!(
        wait_for(Duration::from_secs(5), || {
            invoke(&target, "window_bootstrap", json!({}))
                .is_err()
                .then_some(())
        })
        .is_some(),
        "the late target is released (its window is destroyed)"
    );
    assert!(
        text_page(&t.h.main, &tab).is_ok(),
        "the source keeps the tab"
    );
}

// ---------------------------------------------------------------- AC-29

#[test]
fn ac29_c_secondary_windows_get_fresh_keys_and_only_the_requested_tab() {
    let t = two_windows();
    let w3 = t.h.open_request_window(&t.h.main, &t.ws.request);
    let keys: HashSet<String> = [&t.h.main, &t.w2, &w3]
        .into_iter()
        .map(|w| {
            ok(w, "window_bootstrap", json!({}))["window_key"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(keys.len(), 3, "{keys:?}");
    let b3 = ok(&w3, "window_bootstrap", json!({}));
    assert_eq!(b3["tabs"].as_array().unwrap().len(), 1, "{b3}");
    assert_eq!(b3["tabs"][0]["request_id"], json!(t.ws.request));
    assert_eq!(b3["active_tab"], b3["tabs"][0]["tab_id"]);
}

/// The close hold and `window://close-requested` half of AC-29.e is [manual] (D50):
/// `CloseRequested` only exists inside `App::run`. This proves `window_close` keeps
/// the draft shared with the other window.
#[test]
fn ac29_e_closing_a_window_keeps_the_shared_draft() {
    let t = two_windows();
    set_url(&t.w2, &t.ws.request, "http://kept.example/");
    ok(&t.w2, "window_close", json!({}));
    let seen = ok(&t.h.main, "request_get", json!({ "id": t.ws.request }));
    assert_eq!(seen["request"]["url"], "http://kept.example/");
    assert_eq!(seen["dirty"], true);
}

/// Runs the app's answer to a close request of `w` (what `CloseRequested` does inside
/// `App::run`); returns the `window://close-requested` payloads `w` got.
fn request_close(h: &Harness, w: &Window) -> Vec<Value> {
    let asked = on_window(w, "window://close-requested");
    tauri::async_runtime::block_on(sendrook_app::windows::close_requested(
        h.app.handle().clone(),
        w.label().to_owned(),
    ));
    std::thread::sleep(Duration::from_millis(200));
    asked.all()
}

fn released(w: &Window) -> bool {
    invoke(w, "window_bootstrap", json!({})).is_err()
}

#[test]
fn ac29_e_a_draft_still_open_elsewhere_closes_without_asking() {
    let t = two_windows();
    ok(&t.h.main, "window_bootstrap", json!({}));
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&new_id(), &t.ws.request) }),
    );
    ok(&t.w2, "window_bootstrap", json!({}));
    set_url(&t.w2, &t.ws.request, "http://kept.example/");
    assert_eq!(request_close(&t.h, &t.w2), Vec::<Value>::new());
    assert!(released(&t.w2), "w2 closed at once");
    let seen = ok(&t.h.main, "request_get", json!({ "id": t.ws.request }));
    assert_eq!(seen["request"]["url"], "http://kept.example/");
    assert_eq!(seen["dirty"], true);
}

#[test]
fn ac29_e_a_draft_only_this_window_shows_is_asked_about() {
    let t = two_windows();
    ok(&t.h.main, "window_bootstrap", json!({}));
    let other = create(&t.h.main, json!("Workspace"), "Collection", "Other");
    let elsewhere = create(&t.h.main, json!({ "Collection": other }), "Request", "B");
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&new_id(), &elsewhere) }),
    );
    ok(&t.w2, "window_bootstrap", json!({}));
    set_url(&t.w2, &t.ws.request, "http://mine.example/");
    set_url(&t.h.main, &elsewhere, "http://theirs.example/");
    assert_eq!(request_close(&t.h, &t.w2), vec![json!([t.ws.request])]);
    assert!(!released(&t.w2), "the close waits for the window's answer");
}

/// A window opened on X that closed X (and saved its tabs without it) no longer counts
/// as showing X, so closing the window that does show the draft asks about it; a reload
/// of that window no longer reopens X either.
#[test]
fn ac29_e_a_window_that_closed_its_opening_tab_no_longer_shows_it() {
    let t = two_windows();
    ok(&t.h.main, "window_bootstrap", json!({}));
    ok(
        &t.h.main,
        "workspace_local_set",
        json!({ "state": local_state(&new_id(), &t.ws.request) }),
    );
    ok(&t.w2, "window_bootstrap", json!({}));
    let closed = json!({
        "tabs": [],
        "active_tab": null,
        "secondary_tab": null,
        "focused_pane": "primary"
    });
    ok(&t.w2, "workspace_local_set", json!({ "state": closed }));
    set_url(&t.h.main, &t.ws.request, "http://mine.example/");
    assert_eq!(request_close(&t.h, &t.h.main), vec![json!([t.ws.request])]);
    let reloaded = ok(&t.w2, "window_bootstrap", json!({}));
    assert_eq!(reloaded["tabs"], json!([]), "{reloaded}");
}

/// The pinned flag of a detached tab travels with it.
#[test]
fn ac28_b_a_detached_tab_keeps_its_pinned_flag() {
    let t = two_windows();
    let tab = new_id();
    let mut state = local_state(&tab, &t.ws.request);
    state["tabs"][0]["pinned"] = json!(true);
    ok(&t.h.main, "workspace_local_set", json!({ "state": state }));
    send(&t.h.main, &tab, &t.ws.request);
    let receipt = ok(&t.h.main, "window_detach", json!({ "tabId": tab }));
    let target = t.h.window(receipt["label"].as_str().unwrap());
    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    assert_eq!(transfer["tab"]["pinned"], json!(true), "{transfer}");
}

#[test]
fn ac29_e_a_window_whose_ui_never_loaded_still_closes() {
    let t = two_windows();
    let other = create(&t.h.main, json!("Workspace"), "Collection", "Other");
    let only_here = create(&t.h.main, json!({ "Collection": other }), "Request", "B");
    let w3 = t.h.open_request_window(&t.h.main, &only_here);
    set_url(&w3, &only_here, "http://unasked.example/");
    assert_eq!(request_close(&t.h, &w3), Vec::<Value>::new());
    assert!(released(&w3), "no UI would answer: the window closes");
    let seen = ok(&t.h.main, "request_get", json!({ "id": only_here }));
    assert_eq!(seen["dirty"], true, "the draft stays");
}

/// Hợp đồng (bổ sung D50): `window_close` from a secondary window calls
/// `Engine::remove_window_local(key)` before it returns, so the reply already finds
/// `windows.<key>` gone from `local.yaml` while `main` and the other live window keep
/// their entries; the removal is idempotent, so a later call for the same key (the
/// `Destroyed` handler) leaves the file unchanged.
#[test]
fn ac29_h_window_close_removes_the_secondary_entry_before_returning() {
    let t = two_windows();
    let w3 = t.h.open_request_window(&t.h.main, &t.ws.request);
    let key_of = |w: &Window| {
        ok(w, "window_bootstrap", json!({}))["window_key"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (k2, k3) = (key_of(&t.w2), key_of(&w3));
    for w in [&t.h.main, &t.w2, &w3] {
        ok(
            w,
            "workspace_local_set",
            json!({ "state": local_state(&new_id(), &t.ws.request) }),
        );
    }
    let before = t.ws.local_windows();
    let keys = |m: &serde_json::Map<String, Value>| m.keys().cloned().collect::<HashSet<_>>();
    assert_eq!(
        keys(&before),
        HashSet::from(["main".to_owned(), k2.clone(), k3.clone()])
    );

    ok(&t.w2, "window_close", json!({}));
    let after = t.ws.local_windows();
    assert_eq!(
        keys(&after),
        HashSet::from(["main".to_owned(), k3.clone()]),
        "{k2} must be gone when window_close returns: {}",
        t.ws.local_yaml()
    );
    assert_eq!(after["main"], before["main"], "main's entry is kept");
    assert_eq!(after[&k3], before[&k3], "the live window's entry is kept");

    let text = t.ws.local_yaml();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(t.ws.local_yaml(), text, "removing {k2} again is a no-op");
}

/// The keep-running / exit-with-the-last-window half of AC-29.f is [manual] (D50):
/// process exit only exists inside `App::run`. This proves the IPC half: closing
/// `main` leaves a secondary window working.
#[test]
fn ac29_f_closing_main_leaves_secondary_windows_working() {
    let t = two_windows();
    ok(&t.h.main, "window_close", json!({}));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(tree_root(&t.w2), t.ws.root());
    let tab = new_id();
    let done = send(&t.w2, &tab, &t.ws.request);
    assert!(done.get("Completed").is_some(), "{done}");
    assert!(text_page(&t.w2, &tab).is_ok());
}
