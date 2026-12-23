#![cfg(feature = "acceptance")]
//! Acceptance suite of the request history for the desktop adapter: black-box through
//! `sendrook_app::build_app` on `MockRuntime` (real engine, a localhost server, temp
//! workspace and data dir) plus static checks of the IPC contract.
//!
//! Clause → tests (named after the clause): AC-13.a (contract), AC-13.b, c (data
//! folder in `app_info`), AC-13.d (`history://changed`), AC-13.e, f, h, i, j.
//! AC-13.g is manual: a real restart of the native process is not observable here.

use std::collections::BTreeSet;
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
use tauri::{Manager, WebviewWindow};

type Window = WebviewWindow<MockRuntime>;

const WAIT: Duration = Duration::from_secs(10);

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

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

// ---------------------------------------------------------------- app harness

struct Harness {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    data: tempfile::TempDir,
}

/// The app over a fresh default data folder; `settings` (if any) is written to its
/// `settings.json` first.
fn harness(settings: Option<Value>) -> Harness {
    let data = tempfile::tempdir().unwrap();
    if let Some(s) = settings {
        fs::write(data.path().join("settings.json"), s.to_string()).unwrap();
    }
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
            invoke_key: INVOKE_KEY.to_string(),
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

impl Harness {
    fn ok(&self, cmd: &str, args: Value) -> Value {
        ok(&self.main, cmd, args)
    }

    fn window(&self, label: &str) -> Window {
        wait_for(WAIT, || self.app.get_webview_window(label))
            .unwrap_or_else(|| panic!("window {label} was not created"))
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
    dunce::canonicalize(a).unwrap() == dunce::canonicalize(b).unwrap()
}

// ---------------------------------------------------------------- workspace

/// A workspace (created from the main window) with collection `Users` holding request
/// `List users` aimed at `url`.
struct Ws {
    _parent: tempfile::TempDir,
    root: PathBuf,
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
    set_url(w, &request, url);
    Ws {
        root: parent.path().join("History"),
        _parent: parent,
        request,
    }
}

fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_string()
}

fn set_url(w: &Window, request: &str, url: &str) {
    ok(
        w,
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    ok(w, "request_save", json!({ "id": request }));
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
    listen_live(w, event, move |v| store.lock().unwrap().push(v));
    ev
}

/// Sends `id` in tab `tab`; returns the completed `ResponseView`.
fn send_in(w: &Window, tab: &str, id: &str) -> Value {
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

fn send(w: &Window, id: &str) -> Value {
    send_in(w, &new_id(), id)
}

/// Waits until the main window's workspace lists `n` history entries.
fn wait_entries(w: &Window, n: usize) -> Vec<Value> {
    let query =
        json!({ "query": { "text": null, "request_id": null, "before": null, "limit": 50 } });
    wait_for(WAIT, || {
        let page = ok(w, "history_list", query.clone());
        let entries = page["entries"].as_array().unwrap().clone();
        (entries.len() == n).then_some(entries)
    })
    .unwrap_or_else(|| panic!("history never reached {n} entries"))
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
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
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

// ---------------------------------------------------------------- AC-13.a

fn read(rel: &str) -> String {
    fs::read_to_string(crate_dir().join(rel)).unwrap()
}

fn permissions() -> BTreeSet<String> {
    let caps: Value = serde_json::from_str(&read("capabilities/default.json")).unwrap();
    caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

/// Body line count of `#[tauri::command] fn name` under `src/commands/`.
fn command_lines(name: &str) -> Option<usize> {
    for entry in fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let needle = format!("fn {name}");
        let Some(start) = lines.iter().position(|l| {
            l.contains(&needle)
                && l.split(&needle)
                    .nth(1)
                    .is_some_and(|rest| rest.starts_with(['<', '(']))
        }) else {
            continue;
        };
        let attributed = lines[..start]
            .iter()
            .rev()
            .take(4)
            .any(|l| l.trim_start().starts_with("#[tauri::command"));
        if !attributed {
            continue;
        }
        let (mut depth, mut started) = (0i32, false);
        for (k, line) in lines.iter().enumerate().skip(start) {
            for c in line.chars() {
                match c {
                    '{' => {
                        depth += 1;
                        started = true;
                    }
                    '}' => {
                        depth -= 1;
                        if started && depth == 0 {
                            return Some(k - start + 1);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

/// TypeScript generated from `specta_builder` right now.
fn generated_bindings() -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    fs::read_to_string(path).unwrap()
}

/// Field names of `export type <name> = { ... }` in generated TypeScript.
fn ts_fields(ts: &str, name: &str) -> BTreeSet<String> {
    let head = format!("export type {name} = {{");
    let at = ts.find(&head).unwrap_or_else(|| panic!("no type {name}")) + head.len();
    let body = &ts[at..at + ts[at..].find('}').unwrap()];
    body.split(',')
        .filter_map(|f| f.split(':').next())
        .map(|f| f.trim().trim_end_matches('?').to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

#[test]
fn ac13_a_commands_registered_bound_permitted_and_thin() {
    let generated = generated_bindings();
    assert_eq!(
        generated,
        read("../ui/src/lib/bindings.ts"),
        "bindings.ts differs from what specta_builder generates"
    );
    let build = read("build.rs");
    let perms = permissions();
    for cmd in NEW_COMMANDS {
        assert!(
            generated.contains(&format!(">(\"{cmd}\", ")),
            "specta_builder does not register {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs lacks {cmd}"
        );
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&allow), "capability lacks {allow}");
        let lines = command_lines(cmd).unwrap_or_else(|| panic!("no #[tauri::command] {cmd}"));
        assert!(lines <= 20, "{cmd} spans {lines} lines");
    }
    for (cmd, args) in [
        ("history_list", "{ query }"),
        ("history_get", "{ id }"),
        ("history_view", "{ viewId, id }"),
        ("history_open", "{ viewId, id }"),
        ("history_save", "{ id, parent, name }"),
        ("request_save_as", "{ id, parent, name }"),
        ("history_delete", "{ ids }"),
        ("history_clear", "{ scope }"),
        ("app_data_dir_set", "{ path, expectedRevision }"),
        ("window_run_command", "{ command }"),
        ("workspaces_history_clear", "{ path }"),
        ("response_diff", "{ job, current, baseline, part }"),
    ] {
        assert!(
            generated.contains(&format!("\"{cmd}\", {args}")),
            "specta_builder {cmd} lacks args {args}"
        );
    }
    // The event the app really emits carries exactly the fields the bindings declare.
    let declared = ts_fields(&generated, "HistoryChanged_Serialize");
    let h = harness(None);
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    let changed = on_window(&h.main, "history://changed");
    send(&h.main, &ws.request);
    let got = wait_for(WAIT, || changed.all().into_iter().next())
        .unwrap_or_else(|| panic!("no history://changed after a send"));
    let fields: BTreeSet<String> = got
        .as_object()
        .unwrap_or_else(|| panic!("payload is not an object: {got}"))
        .keys()
        .cloned()
        .collect();
    assert_eq!(fields, declared, "{got}");
    serde_json::from_value::<sendrook_model::HistoryChanged>(got.clone())
        .unwrap_or_else(|e| panic!("{got} is not a HistoryChanged: {e}"));
}

// ---------------------------------------------------------------- AC-13.b, c

#[test]
fn ac13_b_app_info_reports_the_configured_data_dir() {
    let other = tempfile::tempdir().unwrap();
    let d2 = other.path().join("d2");
    fs::create_dir_all(&d2).unwrap();
    let h = harness(Some(json!({ "data_dir": d2.display().to_string() })));
    let info = h.ok("app_info", json!({}));
    assert!(
        same_path(Path::new(info["data_dir"].as_str().unwrap()), &d2),
        "{info}"
    );
    assert_eq!(info["data_dir_warnings"], json!([]));
    assert_eq!(info["history_error"], Value::Null);
}

#[test]
fn ac13_c_unusable_data_dir_falls_back_with_a_one_shot_notice() {
    let other = tempfile::tempdir().unwrap();
    let missing = other.path().join("gone/away");
    let h = harness(Some(json!({ "data_dir": missing.display().to_string() })));
    let info = h.ok("app_info", json!({}));
    assert!(
        same_path(Path::new(info["data_dir"].as_str().unwrap()), h.data.path()),
        "{info}"
    );
    assert_eq!(
        info["data_dir_warnings"][0]["code"],
        "settings.data_dir_unavailable"
    );
    let first = h.ok("app_data_dir_notice", json!({}));
    let codes: Vec<&str> = first["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(codes.contains(&"settings.data_dir_unavailable"), "{first}");
    assert_eq!(h.ok("app_data_dir_notice", json!({})), Value::Null);
}

// ---------------------------------------------------------------- AC-13.d, e, f

#[test]
fn ac13_d_history_changed_reaches_every_window() {
    let h = harness(None);
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    h.ok("window_open_settings", json!({ "section": null }));
    let settings = h.window("settings");
    let on_main = on_window(&h.main, "history://changed");
    let on_settings = on_window(&settings, "history://changed");
    send(&h.main, &ws.request);
    for (name, ev) in [("main", &on_main), ("settings", &on_settings)] {
        let got = wait_for(WAIT, || ev.all().into_iter().next())
            .unwrap_or_else(|| panic!("no history://changed in {name}"));
        assert!(got["revision"].as_u64().is_some(), "{got}");
        assert!(got["workspace_id"].is_string(), "{got}");
    }
}

#[test]
fn ac13_e_unknown_history_id_is_not_found() {
    let h = harness(None);
    let base = server();
    workspace(&h.main, &format!("{base}/users"));
    let e = err(&h.main, "history_get", json!({ "id": new_id() }));
    assert_eq!(e["code"], "history.not_found", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
}

#[test]
fn ac13_f_workspace_history_stats_and_clear() {
    let h = harness(None);
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    send(&h.main, &ws.request);
    wait_entries(&h.main, 1);
    let path = ws.root.display().to_string();
    let info = h.ok("workspaces_info", json!({ "path": path }));
    assert_eq!(info["history"]["entries"], 1, "{info}");
    assert!(info["history"]["bytes"].as_u64().unwrap_or(0) > 0, "{info}");
    assert_eq!(
        h.ok("workspaces_history_clear", json!({ "path": path })),
        json!(1)
    );
    wait_entries(&h.main, 0);
}

// ---------------------------------------------------------------- AC-13.h, i, j

#[test]
fn ac13_h_data_dir_set_only_records_pending() {
    let h = harness(None);
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/users"));
    send(&h.main, &ws.request);
    wait_entries(&h.main, 1);
    let other = tempfile::tempdir().unwrap();
    let target = other.path().join("moved");
    fs::create_dir_all(&target).unwrap();
    let revision = h.ok("settings_get", json!({}))["revision"]
        .as_u64()
        .unwrap();
    let pending = h.ok(
        "app_data_dir_set",
        json!({ "path": target.display().to_string(), "expectedRevision": revision }),
    );
    assert!(
        same_path(Path::new(pending["target"].as_str().unwrap()), &target),
        "{pending}"
    );
    let settings = h.ok("settings_get", json!({}));
    let recorded = settings["settings"]["pending_data_dir"]["target"]
        .as_str()
        .unwrap_or_else(|| panic!("no pending_data_dir: {settings}"));
    assert!(same_path(Path::new(recorded), &target));
    assert!(h.data.path().join("history.sqlite").exists());
    assert!(!target.join("history.sqlite").exists());
}

/// An app whose only window is Settings: no main window was ever created.
fn settings_only(data: &Path) -> (sendrook_app::ReleaseOnDrop<MockRuntime>, Window) {
    let mut context = crate::context();
    context.config_mut().app.windows.clear();
    let app = sendrook_app::build_app(
        mock_builder(),
        sendrook_app::AppOptions {
            data_dir: data.to_path_buf(),
            transform_worker: Some(PathBuf::from(env!("CARGO_BIN_EXE_sendrook-app"))),
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        },
    )
    .build(context)
    .map(sendrook_app::ReleaseOnDrop)
    .unwrap();
    assert!(app.get_webview_window("main").is_none());
    let settings = tauri::WebviewWindowBuilder::new(&*app, "settings", Default::default())
        .build()
        .unwrap();
    (app, settings)
}

#[test]
fn ac13_i_main_window_presence_and_run_command_without_main() {
    let h = harness(None);
    assert_eq!(h.ok("window_has_main", json!({})), json!(true));
    let data = tempfile::tempdir().unwrap();
    let (_app, settings) = settings_only(data.path());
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

#[test]
fn ac13_j_response_diff_without_part_compares_bodies() {
    let h = harness(None);
    let base = server();
    let ws = workspace(&h.main, &format!("{base}/a"));
    let first = send(&h.main, &ws.request);
    set_url(&h.main, &ws.request, &format!("{base}/b"));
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
            .map(|r| r["text"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(of("delete"), ["/a"], "{rows:?}");
    assert_eq!(of("insert"), ["/b"], "{rows:?}");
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
