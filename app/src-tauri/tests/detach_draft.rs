//! Moving a tab that shows an unsaved request: the window's saved tabs leave it out, so
//! the UI passes its name and place to `window_detach` and the target window receives
//! them with the tab from `window_ready`. Tauri adapter on `MockRuntime` with the real
//! capabilities and a real engine.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow};

type Window = WebviewWindow<MockRuntime>;

const WAIT: Duration = Duration::from_secs(10);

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

fn new_id() -> String {
    sendrook_model::Id::new().to_string()
}

/// The app with its `main` window bound to a fresh workspace holding collection `Users`
/// and request `List users` (aimed at a closed port: sends fail at once).
struct Setup {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    collection: String,
    request: String,
    _data: tempfile::TempDir,
    _parent: tempfile::TempDir,
}

fn setup() -> Setup {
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
    let main = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
        .build()
        .unwrap();
    let parent = tempfile::tempdir().unwrap();
    ok(
        &main,
        "workspace_create",
        json!({ "parent": parent.path(), "name": "Move", "template": "Empty", "git": false, "gitignore": false }),
    );
    let create = |parent: Value, kind: &str, name: &str| {
        let made = ok(
            &main,
            "item_create",
            json!({ "parent": parent, "kind": kind, "name": name, "index": null }),
        );
        made[0].as_str().unwrap().to_owned()
    };
    let collection = create(json!("Workspace"), "Collection", "Users");
    let request = create(json!({ "Collection": collection }), "Request", "List users");
    ok(
        &main,
        "request_edit",
        json!({ "id": request, "edit": { "Url": "http://127.0.0.1:9/x" } }),
    );
    Setup {
        app,
        main,
        collection,
        request,
        _data: data,
        _parent: parent,
    }
}

/// A tab of `main` that is not in its saved tabs, owned through a finished send.
fn unsaved_tab(s: &Setup) -> String {
    let tab = new_id();
    let events: Arc<Mutex<Vec<Value>>> = Arc::default();
    let store = Arc::clone(&events);
    s.main.listen(format!("response://{tab}"), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    ok(
        &s.main,
        "request_send",
        json!({ "tabId": tab, "id": s.request, "promptAnswers": {}, "remember": false }),
    );
    let finished = || {
        let all = events.lock().unwrap();
        all.iter()
            .any(|v| !matches!(v, Value::String(s) if s == "Started"))
            .then_some(())
    };
    wait_for(Duration::from_secs(30), finished).expect("the send finished");
    tab
}

/// Detaches `tab` with `args` and returns the tab the target window takes over.
fn moved(s: &Setup, args: Value) -> Value {
    let receipt = ok(&s.main, "window_detach", args);
    let label = receipt["label"].as_str().unwrap().to_owned();
    let target = wait_for(WAIT, || s.app.get_webview_window(&label)).expect("target window");
    let transfer = ok(
        &target,
        "window_ready",
        json!({ "transferId": receipt["transfer_id"] }),
    );
    transfer["tab"].clone()
}

#[test]
fn a_detached_unsaved_tab_reaches_the_target_with_its_name_and_place() {
    let s = setup();
    let tab = unsaved_tab(&s);
    let draft = json!({ "name": "Login", "parent": s.collection });
    let got = moved(&s, json!({ "tabId": tab, "draft": draft }));
    assert_eq!(got["tab_id"], json!(tab), "{got}");
    assert_eq!(got["request_id"], json!(s.request), "{got}");
    assert_eq!(got["draft"], draft, "{got}");
}

#[test]
fn a_detached_tab_without_a_draft_carries_none() {
    let s = setup();
    let tab = unsaved_tab(&s);
    let got = moved(&s, json!({ "tabId": tab }));
    assert_eq!(got["tab_id"], json!(tab), "{got}");
    assert!(got.get("draft").is_none_or(Value::is_null), "{got}");
}
