#![cfg(feature = "acceptance")]
//! Phase M4 (import-export) acceptance suite for the desktop adapter (AC-14.a): the new
//! IPC commands are registered, bound, permitted and thin, `request_export_curl` is
//! gone, and the commands work black-box through `sendrook_app::build_app` on
//! `MockRuntime` (real engine): import preview → commit emits `workspace://changed`,
//! snippet export on a folder is `export.not_a_request`.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance m4::`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow};

type Window = WebviewWindow<MockRuntime>;

/// Commands this phase adds (T2 contract, AR-61).
const NEW_COMMANDS: &[&str] = &[
    "import_preview_paths",
    "import_preview_text",
    "import_commit",
    "request_export_snippet",
    "collection_export",
];

const WAIT: Duration = Duration::from_secs(10);

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn shop_fixture() -> PathBuf {
    crate_dir()
        .join("../../crates/import/tests/acceptance_m4/fixtures/shop.postman_collection.json")
}

fn read(rel: &str) -> String {
    fs::read_to_string(crate_dir().join(rel)).unwrap()
}

// ---------------------------------------------------------------- static contract

fn allow(cmd: &str) -> String {
    format!("allow-{}", cmd.replace('_', "-"))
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

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `(name, body line count)` of every `#[tauri::command]` fn under `src/commands/`.
fn commands_in_source() -> Vec<(String, usize)> {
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

#[test]
fn ac14_a_new_commands_registered_bound_permitted_and_thin() {
    let bindings = read("../ui/src/lib/bindings.ts");
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let perms = permissions();
    let found = commands_in_source();
    for cmd in NEW_COMMANDS {
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            perms.contains(&allow(cmd)),
            "capability lacks {}",
            allow(cmd)
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

#[test]
fn ac14_a_request_export_curl_is_gone() {
    let gone = "request_export_curl";
    assert!(
        !read("build.rs").contains(gone),
        "build.rs still has {gone}"
    );
    assert!(
        !read("../ui/src/lib/bindings.ts").contains(gone),
        "bindings.ts still has {gone}"
    );
    assert!(
        !permissions().contains(&allow(gone)),
        "capability still allows {gone}"
    );
    assert!(
        !commands_in_source().iter().any(|(n, _)| n == gone),
        "#[tauri::command] {gone} still defined"
    );
    let mut sources = Vec::new();
    rust_sources(&crate_dir().join("src"), &mut sources);
    for path in sources {
        assert!(
            !fs::read_to_string(&path).unwrap().contains(gone),
            "{} still mentions {gone}",
            path.display()
        );
    }
}

// ---------------------------------------------------------------- app harness

struct Harness {
    _app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    _data: tempfile::TempDir,
}

fn harness() -> Harness {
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

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }
}

/// Events delivered to listeners of window `w` (targeted at it, or global).
fn on_window(w: &Window, event: &str) -> Events {
    let ev = Events::default();
    let store = Arc::clone(&ev.0);
    listen_live(w, event, move |v| store.lock().unwrap().push(v));
    ev
}

/// A workspace folder `workspace_create` made inside a temporary parent (removed with it).
struct WsDir {
    _parent: tempfile::TempDir,
}

/// Creates the empty workspace `name` (folder `<name>` in a new temporary parent) from window `w`.
fn create_workspace(w: &Window, name: &str) -> WsDir {
    let parent = tempfile::tempdir().unwrap();
    ok(
        w,
        "workspace_create",
        json!({ "parent": parent.path(), "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    WsDir { _parent: parent }
}

fn create(w: &Window, parent: Value, kind: &str, name: &str) -> String {
    let made = ok(
        w,
        "item_create",
        json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
    );
    made[0].as_str().unwrap().to_string()
}

/// A workspace bound to `w` with collection `Users` holding request `List users`
/// and folder `F`; returns `(dir, collection, request, folder)`.
fn workspace(w: &Window) -> (WsDir, String, String, String) {
    let dir = create_workspace(w, "Acceptance M4");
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
        json!({ "id": request, "edit": { "Url": "https://api.x/users" } }),
    );
    ok(w, "request_save", json!({ "id": request }));
    let folder = create(w, json!({ "Collection": collection }), "Folder", "F");
    (dir, collection, request, folder)
}

fn revision(w: &Window) -> u64 {
    ok(w, "env_list", json!({}))["revision"].as_u64().unwrap()
}

// ---------------------------------------------------------------- commands at work

#[test]
fn ac14_a_import_preview_then_commit_emits_workspace_changed() {
    let h = harness();
    let (_dir, _, _, _) = workspace(&h.main);

    let text = ok(
        &h.main,
        "import_preview_text",
        json!({ "text": "curl https://x.test" }),
    );
    assert_eq!(text["sources"][0]["items"][0]["requests"], 1, "{text}");
    // One pending batch (D11): the latest preview replaces the text one.
    let preview = ok(
        &h.main,
        "import_preview_paths",
        json!({ "paths": [shop_fixture()] }),
    );
    let items = preview["sources"][0]["items"].clone();
    assert_eq!(items[0]["requests"], 6, "{preview}");
    let include: Vec<Value> = (items.as_array().unwrap().iter())
        .map(|i| i["key"].clone())
        .collect();

    let changed = on_window(&h.main, "workspace://changed");
    let report = ok(
        &h.main,
        "import_commit",
        json!({
            "id": preview["id"],
            "parent": "Workspace",
            "include": include,
            "expectedVarsRevision": revision(&h.main),
        }),
    );
    let created = report["created"].as_array().expect("created ids");
    assert_eq!(created.len(), 1, "{report}");
    assert!(
        wait_for(WAIT, || (!changed.all().is_empty()).then_some(())).is_some(),
        "import_commit emitted no workspace://changed"
    );
}

#[test]
fn ac14_a_snippet_on_request_and_folder() {
    let h = harness();
    let (_dir, _, request, folder) = workspace(&h.main);

    let snippet = ok(
        &h.main,
        "request_export_snippet",
        json!({ "id": request, "lang": "curl", "resolve": true }),
    );
    let text = snippet["text"].as_str().expect("Snippet.text");
    assert!(text.contains("https://api.x/users"), "{text}");

    let e = err(
        &h.main,
        "request_export_snippet",
        json!({ "id": folder, "lang": "python-requests", "resolve": true }),
    );
    assert_eq!(e["code"], "export.not_a_request", "{e}");
}

#[test]
fn ac14_a_collection_export_writes_postman_file() {
    let h = harness();
    let (_dir, collection, _, _) = workspace(&h.main);
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("Users.postman_collection.json");
    let saved = ok(
        &h.main,
        "collection_export",
        json!({ "id": collection, "format": "postman", "path": path }),
    );
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(saved["bytes"].as_u64(), Some(written.len() as u64));
    let doc: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(doc["info"]["name"], "Users");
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
