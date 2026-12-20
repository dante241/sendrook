//! Harness of the interop app suite: `sendrook_app::build_app` on `MockRuntime` (real
//! engine), IPC invocation as the webview does it, and static reads of the contract files.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow};

pub type Window = WebviewWindow<MockRuntime>;

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn read(rel: &str) -> String {
    fs::read_to_string(crate_dir().join(rel)).unwrap()
}

pub fn allow(cmd: &str) -> String {
    format!("allow-{}", cmd.replace('_', "-"))
}

/// Permission identifiers of the default capability.
pub fn permissions() -> BTreeSet<String> {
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

/// `(name, body line count)` of every `#[tauri::command]` fn under `src/commands/`.
pub fn commands_in_source() -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if !lines[i].trim_start().starts_with("#[tauri::command") {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while !lines[j].contains("fn ") {
                j += 1;
            }
            let after = lines[j].split("fn ").nth(1).unwrap();
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let (mut depth, mut started, mut end) = (0i32, false, j);
            'outer: for (k, line) in lines.iter().enumerate().skip(j) {
                for c in line.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            started = true;
                        }
                        '}' => {
                            depth -= 1;
                            if started && depth == 0 {
                                end = k;
                                break 'outer;
                            }
                        }
                        _ => {}
                    }
                }
            }
            out.push((name, end - j + 1));
            i = end + 1;
        }
    }
    out
}

pub struct Harness {
    _app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    _data: tempfile::TempDir,
}

/// The app on `MockRuntime` with its data in `data`, and its `main` window, built on the
/// binary root's `crate::context()`.
pub fn build_mock_app(
    data: &std::path::Path,
) -> (sendrook_app::ReleaseOnDrop<MockRuntime>, Window) {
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
    .build(crate::context())
    .map(sendrook_app::ReleaseOnDrop)
    .unwrap();
    let main = match app.get_webview_window("main") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap(),
    };
    (app, main)
}

pub fn harness() -> Harness {
    let data = tempfile::tempdir().unwrap();
    let (app, main) = build_mock_app(data.path());
    Harness {
        _app: app,
        main,
        _data: data,
    }
}

#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";

/// Invokes `cmd` as the webview `w` would; `Err` is the IPC error value.
pub fn invoke(w: &Window, cmd: &str, args: Value) -> Result<Value, Value> {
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

pub fn ok(w: &Window, cmd: &str, args: Value) -> Value {
    invoke(w, cmd, args).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

pub fn err(w: &Window, cmd: &str, args: Value) -> Value {
    match invoke(w, cmd, args) {
        Ok(v) => panic!("{cmd} unexpectedly succeeded with {v}"),
        Err(e) => e,
    }
}

/// A workspace folder `workspace_create` made inside a temporary parent (removed with it).
pub struct WsDir {
    _parent: tempfile::TempDir,
}

/// Creates and binds the empty workspace `name` to window `w`.
pub fn create_workspace(w: &Window, name: &str) -> WsDir {
    let parent = tempfile::tempdir().unwrap();
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent.path(), "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    WsDir { _parent: parent }
}

pub fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_string()
}

pub fn revision(w: &Window) -> u64 {
    ok(w, "env_list", json!({}))["revision"].as_u64().unwrap()
}

/// Every item key of an `ImportBatch` value.
pub fn keys(batch: &Value) -> Vec<Value> {
    batch["sources"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["items"].as_array().unwrap().iter())
        .map(|i| i["key"].clone())
        .collect()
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
