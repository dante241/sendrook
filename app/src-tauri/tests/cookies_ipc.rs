//! Cookie jar commands and `cookies://changed` through the Tauri adapter on
//! `MockRuntime` with the real capabilities (`generate_context!`) and a real engine:
//! two workspaces, windows bound to each. Tests are named after the clause they prove.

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

const PERSISTENT_VALUE: &str = "appval7";

// ---------------------------------------------------------------- app harness

struct Harness {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    data: tempfile::TempDir,
}

fn harness() -> Harness {
    let data = tempfile::tempdir().unwrap();
    let app = sendrook_app::build_app(
        mock_builder(),
        sendrook_app::AppOptions {
            data_dir: data.path().to_path_buf(),
            transform_worker: None,
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        },
    )
    .build(crate::context())
    .map(sendrook_app::ReleaseOnDrop)
    .unwrap();
    let main = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
        .build()
        .unwrap();
    Harness { app, main, data }
}

impl Harness {
    fn open_window(&self, from: &Window, target: Value) -> Window {
        let receipt = ok(from, "window_open", json!({ "target": target }));
        let label = receipt["label"].as_str().unwrap().to_owned();
        let app: &AppHandle<MockRuntime> = self.app.handle();
        wait_for(Duration::from_secs(5), || app.get_webview_window(&label))
            .unwrap_or_else(|| panic!("window {label} was not created"))
    }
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

// ---------------------------------------------------------------- workspaces

/// A workspace with one request pointing at `url`, created from `w` (which becomes
/// bound to it).
struct Ws {
    dir: WsDir,
    request: String,
}

impl Ws {
    fn id(&self) -> String {
        let text = fs::read_to_string(self.dir.path().join("sendrook.yaml")).unwrap();
        let manifest: Value = sendrook_model::from_yaml(&text).unwrap();
        manifest["id"].as_str().unwrap().to_owned()
    }
}

fn workspace(w: &Window, url: &str) -> Ws {
    let dir = create_workspace(w, "Cookies");
    let collection = create(w, json!("Workspace"), "Collection", "C");
    let request = create(w, json!({ "Collection": collection }), "Request", "R");
    ok(
        w,
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    ok(w, "request_save", json!({ "id": request }));
    Ws { dir, request }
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

/// Creates the empty workspace `name` (folder `<name>` in a new temporary parent) from window `w`.
fn create_workspace(w: &Window, name: &str) -> WsDir {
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

fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_owned()
}

fn row(name: &str, value: &str) -> Value {
    json!({
        "domain": "127.0.0.1",
        "path": "/",
        "name": name,
        "value": value,
        "expires": null,
        "secure": false,
        "http_only": false,
        "same_site": null,
        "host_only": true,
        "persistent": false,
    })
}

fn names(snapshot: &Value) -> Vec<String> {
    let mut names: Vec<String> = snapshot["cookies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------- events

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    fn wait(&self, n: usize) -> Vec<Value> {
        wait_for(Duration::from_secs(10), || {
            let len = self.0.lock().unwrap().len();
            (len >= n).then(|| self.all())
        });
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

/// Sends `request` from `w` in a new tab; waits for its terminal response event.
fn send(w: &Window, request: &str) -> Value {
    let tab = sendrook_model::Id::new().to_string();
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": request, "promptAnswers": {}, "remember": false }),
    );
    wait_for(Duration::from_secs(30), || {
        ev.all()
            .into_iter()
            .find(|v| !matches!(v, Value::String(s) if s == "Started"))
    })
    .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()))
}

// ---------------------------------------------------------------- localhost server

/// Answers everything with 200 and a persistent `sid2` cookie.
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
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\nSet-Cookie: sid2={PERSISTENT_VALUE}; Max-Age=3600; Path=/\r\n\r\nok"
                );
                let _ = s.write_all(head.as_bytes());
            });
        }
    });
    base
}

/// Main and a second window on workspace A, a third window on workspace B.
struct Two {
    h: Harness,
    a: Ws,
    also_a: Window,
    on_b: Window,
}

fn two_workspaces() -> Two {
    let base = serve();
    let h = harness();
    let b = workspace(&h.main, &format!("{base}/b"));
    let a = workspace(&h.main, &format!("{base}/a"));
    let on_b = h.open_window(
        &h.main,
        json!({ "type": "workspace", "path": b.dir.path() }),
    );
    let also_a = h.open_window(
        &h.main,
        json!({ "type": "request", "request_id": a.request }),
    );
    std::thread::sleep(Duration::from_millis(500));
    Two { h, a, also_a, on_b }
}

// ---------------------------------------------------------------- AC-15

#[test]
fn ac15_f_cookie_edits_reach_every_window_of_the_workspace_only() {
    let t = two_workspaces();
    let main_ev = on_window(&t.h.main, "cookies://changed");
    let a_ev = on_window(&t.also_a, "cookies://changed");
    let b_ev = on_window(&t.on_b, "cookies://changed");

    let listed = ok(&t.h.main, "cookie_list", json!({}));
    assert_eq!(listed["revision"], json!(0), "{listed}");
    let set = ok(
        &t.h.main,
        "cookie_set",
        json!({ "row": row("a", "1"), "expectedRevision": 0 }),
    );
    assert_eq!(set["revision"], json!(1), "{set}");
    assert_eq!(names(&set), vec!["a".to_owned()]);

    let want = json!({ "revision": 1 });
    assert_eq!(main_ev.wait(1), vec![want.clone()]);
    assert_eq!(a_ev.wait(1), vec![want]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        b_ev.all().is_empty(),
        "workspace B's window got {:?}",
        b_ev.all()
    );
    let on_b = ok(&t.on_b, "cookie_list", json!({}));
    assert!(
        names(&on_b).is_empty(),
        "workspace B shares A's jar: {on_b}"
    );

    let deleted = ok(
        &t.also_a,
        "cookie_delete",
        json!({ "domain": "127.0.0.1", "path": "/", "name": "a", "expectedRevision": 1 }),
    );
    assert_eq!(deleted["revision"], json!(2), "{deleted}");
    assert!(names(&deleted).is_empty());
    let cleared = ok(
        &t.h.main,
        "cookie_clear",
        json!({ "domain": null, "expectedRevision": 2 }),
    );
    assert_eq!(cleared["revision"], json!(3), "{cleared}");
    let revisions =
        |ev: &Events| -> Vec<Value> { ev.wait(3).iter().map(|v| v["revision"].clone()).collect() };
    assert_eq!(revisions(&main_ev), vec![json!(1), json!(2), json!(3)]);
    assert_eq!(revisions(&a_ev), vec![json!(1), json!(2), json!(3)]);
    assert!(
        b_ev.all().is_empty(),
        "workspace B's window got {:?}",
        b_ev.all()
    );
}

#[test]
fn ac15_f_a_send_storing_a_cookie_notifies_the_workspace_windows() {
    let t = two_workspaces();
    let main_ev = on_window(&t.h.main, "cookies://changed");
    let a_ev = on_window(&t.also_a, "cookies://changed");
    let b_ev = on_window(&t.on_b, "cookies://changed");

    send(&t.also_a, &t.a.request);

    assert_eq!(main_ev.wait(1), vec![json!({ "revision": 1 })]);
    assert_eq!(a_ev.wait(1), vec![json!({ "revision": 1 })]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        b_ev.all().is_empty(),
        "workspace B's window got {:?}",
        b_ev.all()
    );
    let listed = ok(&t.h.main, "cookie_list", json!({}));
    assert_eq!(names(&listed), vec!["sid2".to_owned()]);
    assert_eq!(listed["cookies"][0]["persistent"], json!(true));
}

#[test]
fn ac15_e_a_stale_revision_is_refused_over_ipc() {
    let t = two_workspaces();
    ok(
        &t.h.main,
        "cookie_set",
        json!({ "row": row("a", "1"), "expectedRevision": 0 }),
    );
    let e = invoke(
        &t.h.main,
        "cookie_set",
        json!({ "row": row("b", "2"), "expectedRevision": 0 }),
    )
    .expect_err("a stale revision must fail");
    assert_eq!(e["code"], json!("cookies.stale_revision"), "{e}");
    assert_eq!(
        names(&ok(&t.h.main, "cookie_list", json!({}))),
        vec!["a".to_owned()]
    );
}

#[test]
fn ac15_b_the_app_saves_persistent_cookies_under_its_data_dir() {
    let t = two_workspaces();
    send(&t.h.main, &t.a.request);

    let file: PathBuf =
        t.h.data
            .path()
            .join("cookies")
            .join(format!("{}.json", t.a.id()));
    let text = wait_for(Duration::from_secs(5), || fs::read_to_string(&file).ok())
        .unwrap_or_else(|| panic!("{} not written", file.display()));
    assert!(text.contains(PERSISTENT_VALUE), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{mode:o}");
    }
    assert!(
        !contains_value(t.a.dir.path()),
        "cookie value in workspace files"
    );
}

fn contains_value(dir: &Path) -> bool {
    fs::read_dir(dir).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            contains_value(&path)
        } else {
            fs::read(&path)
                .unwrap_or_default()
                .windows(PERSISTENT_VALUE.len())
                .any(|w| w == PERSISTENT_VALUE.as_bytes())
        }
    })
}
