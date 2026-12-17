//! History, data folder, window and diff-part commands through the Tauri adapter on
//! `MockRuntime` with the real capabilities (`generate_context!`), a real engine, a
//! localhost server and temporary workspace and data folders; plus the generated
//! bindings and the View menu entry of the history.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, Manager, WebviewWindow};

const NEW_COMMANDS: &[&str] = &[
    "history_list",
    "history_get",
    "history_view",
    "history_open",
    "history_save",
    "history_delete",
    "history_clear",
    "request_save_as",
    "app_data_dir_set",
    "app_data_dir_notice",
    "app_restart",
    "window_run_command",
    "window_has_main",
    "workspaces_history_clear",
];

type Window = WebviewWindow<MockRuntime>;

const WAIT: Duration = Duration::from_secs(10);

fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

// ---------------------------------------------------------------- app harness

struct Harness {
    app: App<MockRuntime>,
    main: Window,
    data: tempfile::TempDir,
}

fn harness() -> Harness {
    harness_with(None)
}

/// The app over a fresh default data folder; `settings` (if any) is written to its
/// `settings.json` first.
fn harness_with(settings: Option<Value>) -> Harness {
    let data = tempfile::tempdir().unwrap();
    if let Some(s) = settings {
        fs::write(data.path().join("settings.json"), s.to_string()).unwrap();
    }
    start(data)
}

/// The app over the prepared default data folder `data`.
fn start(data: tempfile::TempDir) -> Harness {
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
    .build(context())
    .unwrap();
    let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    Harness { app, main, data }
}

/// The app's real context (capabilities included); `generate_context!` may expand only
/// once per test binary.
fn context() -> tauri::Context<MockRuntime> {
    tauri::generate_context!()
}

impl Harness {
    fn window(&self, label: &str) -> Window {
        wait_for(WAIT, || self.app.get_webview_window(label))
            .unwrap_or_else(|| panic!("window {label} was not created"))
    }

    fn settings_window(&self) -> Window {
        ok(
            &self.main,
            "window_open_settings",
            json!({ "section": null }),
        );
        self.window("settings")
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
    invoke(w, cmd, args).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

fn err(w: &Window, cmd: &str, args: Value) -> Value {
    match invoke(w, cmd, args) {
        Ok(v) => panic!("{cmd} unexpectedly succeeded with {v}"),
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

fn same_path(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap() == b.canonicalize().unwrap()
}

// ---------------------------------------------------------------- workspace

/// A workspace (created from `w`, which becomes bound to it) with collection `Users`
/// holding request `List users` aimed at `url`.
struct Ws {
    _parent: tempfile::TempDir,
    root: PathBuf,
    collection: String,
    request: String,
}

fn workspace(w: &Window, url: &str) -> Ws {
    let parent = tempfile::tempdir().unwrap();
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent.path(), "name": "History", "template": "Empty", "git": false, "gitignore": false }),
    );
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
        root: parent.path().join("History"),
        _parent: parent,
        collection,
        request,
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

// ---------------------------------------------------------------- events

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }
}

fn on_window(w: &Window, event: &str) -> Events {
    let ev = Events::default();
    let store = Arc::clone(&ev.0);
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    ev
}

/// Sends `id` in a new tab; returns the completed `ResponseView`.
fn send(w: &Window, id: &str) -> Value {
    let tab = new_id();
    let ev = on_window(w, &format!("response://{tab}"));
    ok(
        w,
        "request_send",
        json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false }),
    );
    let done = wait_for(Duration::from_secs(60), || {
        ev.all()
            .into_iter()
            .find(|v| !matches!(v, Value::String(s) if s == "Started"))
    })
    .unwrap_or_else(|| panic!("no terminal response event, got {:?}", ev.all()));
    done.get("Completed")
        .cloned()
        .unwrap_or_else(|| panic!("expected Completed, got {done}"))
}

fn query(limit: u32, before: Value) -> Value {
    json!({ "query": { "text": null, "request_id": null, "before": before, "limit": limit } })
}

/// Waits until the workspace of `w` lists `n` history entries (newest first).
fn wait_entries(w: &Window, n: usize) -> Vec<Value> {
    wait_for(WAIT, || {
        let page = ok(w, "history_list", query(50, Value::Null));
        let entries = page["entries"].as_array().unwrap().clone();
        (entries.len() == n).then_some(entries)
    })
    .unwrap_or_else(|| panic!("history never reached {n} entries"))
}

fn ids(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

// ---------------------------------------------------------------- server

/// Localhost server: body = request path, `X-Request-Id` = call number.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let calls = Arc::clone(&calls);
            std::thread::spawn(move || {
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&got);
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
                let out = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Request-Id: {n}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                    path.len()
                );
                let _ = s.write_all(out.as_bytes());
            });
        }
    });
    base
}

/// A harness whose main window has a workspace aimed at the server, sent `sends` times.
fn sent(sends: usize) -> (Harness, Ws, Vec<Value>) {
    let h = harness();
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    for _ in 0..sends {
        send(&h.main, &ws.request);
    }
    let entries = wait_entries(&h.main, sends);
    (h, ws, entries)
}

// ---------------------------------------------------------------- data folder

#[test]
fn app_info_without_a_data_dir_setting_reports_the_default_folder() {
    let h = harness();
    let info = ok(&h.main, "app_info", json!({}));
    assert!(
        same_path(Path::new(info["data_dir"].as_str().unwrap()), h.data.path()),
        "{info}"
    );
    assert_eq!(info["data_dir_warnings"], json!([]), "{info}");
    assert_eq!(info["history_error"], Value::Null, "{info}");
    assert_eq!(ok(&h.main, "app_data_dir_notice", json!({})), Value::Null);
}

#[test]
fn app_data_dir_set_refuses_a_relative_folder_over_ipc() {
    let h = harness();
    let revision = ok(&h.main, "settings_get", json!({}))["revision"]
        .as_u64()
        .unwrap();
    let e = err(
        &h.main,
        "app_data_dir_set",
        json!({ "path": "relative/data", "expectedRevision": revision }),
    );
    assert_eq!(e["code"], "settings.invalid_data_dir", "{e}");
    assert_eq!(e["detail"]["reason"], "relative", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    let settings = ok(&h.main, "settings_get", json!({}));
    assert_eq!(
        settings["settings"]["pending_data_dir"],
        Value::Null,
        "{settings}"
    );
}

// ---------------------------------------------------------------- history

#[test]
fn history_list_pages_with_the_query_cursor() {
    let (h, _ws, entries) = sent(2);
    let first = ok(&h.main, "history_list", query(1, Value::Null));
    assert_eq!(first["entries"].as_array().unwrap().len(), 1, "{first}");
    assert_eq!(first["entries"][0]["id"], entries[0]["id"]);
    assert!(first["next"].is_object(), "{first}");
    let second = ok(&h.main, "history_list", query(1, first["next"].clone()));
    assert_eq!(second["entries"][0]["id"], entries[1]["id"], "{second}");
}

#[test]
fn history_get_returns_the_recorded_entry() {
    let (h, ws, entries) = sent(1);
    let id = entries[0]["id"].clone();
    let entry = ok(&h.main, "history_get", json!({ "id": id }));
    assert_eq!(entry["summary"]["id"], id, "{entry}");
    assert_eq!(entry["summary"]["request_id"], json!(ws.request), "{entry}");
    assert_eq!(entry["response"]["status"], json!(200), "{entry}");
}

#[test]
fn history_view_shows_the_stored_response_under_the_given_view_id() {
    let (h, _ws, entries) = sent(1);
    let view_id = new_id();
    let view = ok(
        &h.main,
        "history_view",
        json!({ "viewId": view_id, "id": entries[0]["id"] }),
    );
    assert_eq!(view["status"], json!(200), "{view}");
    let page = ok(
        &h.main,
        "response_text",
        json!({ "tabId": view_id, "mode": "Raw", "start": 0, "count": 10 }),
    );
    assert_eq!(page["lines"], json!(["/users"]), "{page}");
}

#[test]
fn history_open_then_request_save_as_saves_the_draft_under_the_parent() {
    let (h, ws, entries) = sent(1);
    let view_id = new_id();
    let opened = ok(
        &h.main,
        "history_open",
        json!({ "viewId": view_id, "id": entries[0]["id"] }),
    );
    let draft = opened["draft"]["request"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(draft, ws.request, "{opened}");
    assert_eq!(opened["view"]["status"], json!(200), "{opened}");
    let page = ok(
        &h.main,
        "response_text",
        json!({ "tabId": view_id, "mode": "Raw", "start": 0, "count": 10 }),
    );
    assert_eq!(page["lines"], json!(["/users"]), "{page}");

    let saved = ok(
        &h.main,
        "request_save_as",
        json!({ "id": draft, "parent": ws.collection, "name": "Users again" }),
    );
    assert_eq!(saved["request_id"], json!(draft), "{saved}");
    let tree = ok(&h.main, "workspace_tree", json!({})).to_string();
    assert!(tree.contains(&draft), "{tree}");
    assert!(tree.contains("Users again"), "{tree}");
}

#[test]
fn history_save_adds_a_new_request_and_refuses_a_missing_parent() {
    let (h, ws, entries) = sent(1);
    let id = entries[0]["id"].clone();
    let saved = ok(
        &h.main,
        "history_save",
        json!({ "id": id, "parent": ws.collection, "name": null }),
    );
    let new_request = saved["request_id"].as_str().unwrap().to_owned();
    assert_ne!(new_request, ws.request, "{saved}");
    let tree = ok(&h.main, "workspace_tree", json!({})).to_string();
    assert!(tree.contains(&new_request), "{tree}");

    let missing = new_id();
    let e = err(
        &h.main,
        "history_save",
        json!({ "id": id, "parent": missing, "name": null }),
    );
    assert_eq!(e["code"], "history.parent_missing", "{e}");
    let e = err(
        &h.main,
        "history_save",
        json!({ "id": new_id(), "parent": ws.collection, "name": null }),
    );
    assert_eq!(e["code"], "history.not_found", "{e}");
}

#[test]
fn history_delete_and_clear_count_and_notify_the_windows() {
    let (h, _ws, entries) = sent(3);
    let changed = on_window(&h.main, "history://changed");
    let all = ids(&entries);

    let deleted = ok(&h.main, "history_delete", json!({ "ids": [all[0]] }));
    assert_eq!(deleted, json!(1));
    assert_eq!(ids(&wait_entries(&h.main, 2)), all[1..].to_vec());
    let got = wait_for(WAIT, || changed.all().into_iter().next())
        .unwrap_or_else(|| panic!("no history://changed after a delete"));
    assert!(got["workspace_id"].is_string(), "{got}");
    assert!(got["revision"].as_u64().is_some(), "{got}");

    let cleared = ok(
        &h.main,
        "history_clear",
        json!({ "scope": { "scope": "workspace" } }),
    );
    assert_eq!(cleared, json!(2));
    wait_entries(&h.main, 0);
    wait_for(WAIT, || (changed.all().len() >= 2).then_some(()))
        .unwrap_or_else(|| panic!("no history://changed after a clear"));
    assert_eq!(
        ok(
            &h.main,
            "history_clear",
            json!({ "scope": { "scope": "all" } })
        ),
        json!(0)
    );
}

// ---------------------------------------------------------------- diff part

#[test]
fn response_diff_with_the_headers_part_compares_header_lines() {
    let h = harness();
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/same"));
    let first = send(&h.main, &ws.request);
    let second = send(&h.main, &ws.request);
    let snapshot = |v: &Value| json!({ "type": "snapshot", "id": v["snapshot_id"] });
    let view = ok(
        &h.main,
        "response_diff",
        json!({
            "job": new_id(),
            "current": snapshot(&second),
            "baseline": snapshot(&first),
            "part": "headers",
        }),
    );
    let doc = view["id"].as_str().unwrap();
    let page = ok(
        &h.main,
        "response_diff_page",
        json!({ "document": doc, "start": 0, "count": 1000 }),
    );
    let rows = page["rows"].as_array().unwrap();
    let of = |kind: &str| -> Vec<String> {
        rows.iter()
            .filter(|r| r["kind"] == kind)
            .map(|r| r["text"].as_str().unwrap().to_ascii_lowercase())
            .collect()
    };
    assert!(
        of("delete").iter().any(|t| t == "x-request-id: 1"),
        "{rows:?}"
    );
    assert!(
        of("insert").iter().any(|t| t == "x-request-id: 2"),
        "{rows:?}"
    );
}

#[test]
fn response_diff_without_a_part_compares_bodies() {
    let h = harness();
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/a"));
    let first = send(&h.main, &ws.request);
    ok(
        &h.main,
        "request_edit",
        json!({ "id": ws.request, "edit": { "Url": format!("{base}/b") } }),
    );
    ok(&h.main, "request_save", json!({ "id": ws.request }));
    let second = send(&h.main, &ws.request);
    let snapshot = |v: &Value| json!({ "type": "snapshot", "id": v["snapshot_id"] });
    let view = ok(
        &h.main,
        "response_diff",
        json!({ "job": new_id(), "current": snapshot(&second), "baseline": snapshot(&first) }),
    );
    let doc = view["id"].as_str().unwrap();
    let page = ok(
        &h.main,
        "response_diff_page",
        json!({ "document": doc, "start": 0, "count": 1000 }),
    );
    let rows = page["rows"].as_array().unwrap();
    let of = |kind: &str| -> Vec<String> {
        rows.iter()
            .filter(|r| r["kind"] == kind)
            .map(|r| r["text"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(of("delete"), ["/a"], "{rows:?}");
    assert_eq!(of("insert"), ["/b"], "{rows:?}");
}

// ---------------------------------------------------------------- configured data folder

#[test]
fn app_info_reports_the_configured_data_dir() {
    let other = tempfile::tempdir().unwrap();
    let d2 = other.path().join("d2");
    fs::create_dir_all(&d2).unwrap();
    let h = harness_with(Some(json!({ "data_dir": d2.display().to_string() })));
    let info = ok(&h.main, "app_info", json!({}));
    assert!(
        same_path(Path::new(info["data_dir"].as_str().unwrap()), &d2),
        "{info}"
    );
    assert_eq!(info["data_dir_warnings"], json!([]), "{info}");
    assert_eq!(info["history_error"], Value::Null, "{info}");
}

#[test]
fn an_unusable_data_dir_falls_back_with_a_one_shot_notice() {
    let other = tempfile::tempdir().unwrap();
    let missing = other.path().join("gone/away");
    let h = harness_with(Some(json!({ "data_dir": missing.display().to_string() })));
    let info = ok(&h.main, "app_info", json!({}));
    assert!(
        same_path(Path::new(info["data_dir"].as_str().unwrap()), h.data.path()),
        "{info}"
    );
    assert_eq!(
        info["data_dir_warnings"][0]["code"], "settings.data_dir_unavailable",
        "{info}"
    );
    let first = ok(&h.main, "app_data_dir_notice", json!({}));
    let codes: Vec<&str> = first["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(codes.contains(&"settings.data_dir_unavailable"), "{first}");
    assert_eq!(ok(&h.main, "app_data_dir_notice", json!({})), Value::Null);
}

#[test]
fn app_data_dir_set_only_records_the_pending_folder() {
    let (h, _ws, _) = sent(1);
    let other = tempfile::tempdir().unwrap();
    let target = other.path().join("moved");
    fs::create_dir_all(&target).unwrap();
    let revision = ok(&h.main, "settings_get", json!({}))["revision"]
        .as_u64()
        .unwrap();
    let pending = ok(
        &h.main,
        "app_data_dir_set",
        json!({ "path": target.display().to_string(), "expectedRevision": revision }),
    );
    assert!(
        same_path(Path::new(pending["target"].as_str().unwrap()), &target),
        "{pending}"
    );
    let settings = ok(&h.main, "settings_get", json!({}));
    let recorded = settings["settings"]["pending_data_dir"]["target"]
        .as_str()
        .unwrap_or_else(|| panic!("no pending_data_dir: {settings}"));
    assert!(same_path(Path::new(recorded), &target));
    assert!(h.data.path().join("history.sqlite").exists());
    assert!(!target.join("history.sqlite").exists());
}

// ---------------------------------------------------------------- windows and workspaces

#[test]
fn history_changed_reaches_every_open_window() {
    let h = harness();
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    let receipt = ok(
        &h.main,
        "window_open",
        json!({ "target": { "type": "request", "request_id": ws.request } }),
    );
    let second = h.window(receipt["label"].as_str().unwrap());
    let settings = h.settings_window();
    let listening = [
        ("main", on_window(&h.main, "history://changed")),
        ("second", on_window(&second, "history://changed")),
        ("settings", on_window(&settings, "history://changed")),
    ];
    send(&h.main, &ws.request);
    for (name, ev) in &listening {
        let got = wait_for(WAIT, || ev.all().into_iter().next())
            .unwrap_or_else(|| panic!("no history://changed in the {name} window"));
        assert!(got["workspace_id"].is_string(), "{got}");
        assert!(got["revision"].as_u64().is_some(), "{got}");
    }
}

#[test]
fn history_get_of_an_unknown_id_is_not_found() {
    let h = harness();
    let base = server();
    workspace(&h.main, &format!("{base}/users"));
    let e = err(&h.main, "history_get", json!({ "id": new_id() }));
    assert_eq!(e["code"], "history.not_found", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
}

#[test]
fn workspaces_info_reports_history_and_workspaces_history_clear_counts() {
    let (h, ws, _) = sent(2);
    let path = ws.root.display().to_string();
    let info = ok(&h.main, "workspaces_info", json!({ "path": path }));
    assert_eq!(info["history"]["entries"], json!(2), "{info}");
    assert!(
        info["history"]["bytes"].as_u64().is_some_and(|b| b > 0),
        "{info}"
    );
    assert_eq!(
        ok(&h.main, "workspaces_history_clear", json!({ "path": path })),
        json!(2)
    );
    wait_entries(&h.main, 0);
}

#[test]
fn window_has_main_and_run_command_without_a_main_window() {
    let h = harness();
    assert_eq!(ok(&h.main, "window_has_main", json!({})), json!(true));
    let settings = h.settings_window();
    assert_eq!(ok(&settings, "window_has_main", json!({})), json!(true));

    // The mock runtime never unregisters a destroyed window, so the app without a
    // main window is one where only the settings window was created.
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
    .build(context())
    .unwrap();
    let settings = tauri::WebviewWindowBuilder::new(&app, "settings", Default::default())
        .build()
        .unwrap();
    let commands = on_window(&settings, "menu://command");
    assert_eq!(ok(&settings, "window_has_main", json!({})), json!(false));
    assert_eq!(
        ok(
            &settings,
            "window_run_command",
            json!({ "command": "toggle-history" })
        ),
        Value::Null
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(commands.all().is_empty(), "{:?}", commands.all());
}

// ---------------------------------------------------------------- bindings and menu

#[test]
fn the_command_list_and_the_committed_bindings_name_every_new_command() {
    let dir = tempfile::tempdir().unwrap();
    let generated = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &generated)
        .unwrap();
    let generated = fs::read_to_string(&generated).unwrap();
    let committed =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts"))
            .unwrap();
    for cmd in NEW_COMMANDS {
        let quoted = format!("\"{cmd}\"");
        assert!(generated.contains(&quoted), "specta_builder lacks {cmd}");
        assert!(committed.contains(&quoted), "bindings.ts lacks {cmd}");
    }
    assert!(
        committed.contains("\"response_diff\", { job, current, baseline, part }"),
        "bindings.ts response_diff lacks part"
    );
}

#[test]
fn the_view_menu_has_the_history_item_running_toggle_history() {
    for lang in ["en", "vi"] {
        let ftl = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../locales/{lang}/menu.ftl")),
        )
        .unwrap();
        let value = ftl
            .lines()
            .find_map(|l| l.strip_prefix("menu-view-history = "))
            .unwrap_or_else(|| panic!("{lang}/menu.ftl lacks menu-view-history"))
            .trim()
            .to_owned();
        let labels = sendrook_app::menu::labels(lang);
        let item = labels
            .menus
            .iter()
            .flat_map(|m| &m.items)
            .find_map(|e| match e {
                sendrook_app::menu::MenuEntry::Command { id, label, .. }
                    if id == "toggle-history" =>
                {
                    Some(label.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no toggle-history menu item ({lang})"));
        assert_eq!(item, value, "{lang}");
    }
}

#[test]
fn app_info_reports_a_history_store_that_cannot_open() {
    let data = tempfile::tempdir().unwrap();
    fs::create_dir_all(data.path().join("history.sqlite")).unwrap();
    let h = start(data);
    let info = ok(&h.main, "app_info", json!({}));
    let code = info["history_error"]["code"]
        .as_str()
        .unwrap_or_else(|| panic!("no history_error: {info}"));
    assert!(code.starts_with("history."), "{info}");
    assert!(
        info["history_error"]["message"]
            .as_str()
            .is_some_and(|m| !m.is_empty()),
        "{info}"
    );
}
