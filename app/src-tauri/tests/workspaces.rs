//! Recent-workspace management through the Tauri adapter on `MockRuntime` with the real
//! capabilities and a real engine: each `workspaces_*` command passes its arguments
//! through and keeps the engine's error `code`; the single `workspaces` window; and
//! `workspaces_open` focusing the window that shows a root or opening one on it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow};

type Window = WebviewWindow<MockRuntime>;

struct Harness {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    _data: tempfile::TempDir,
}

/// The app with its `main` window (setup only runs inside `App::run`, so the test
/// creates it like the config would).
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
    Harness {
        app,
        main,
        _data: data,
    }
}

impl Harness {
    fn ok(&self, cmd: &str, args: Value) -> Value {
        invoke(&self.main, cmd, args).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
    }

    /// `code` and `detail` of a call expected to fail.
    fn err(&self, cmd: &str, args: Value) -> (String, Value) {
        match invoke(&self.main, cmd, args) {
            Ok(v) => panic!("{cmd} unexpectedly succeeded with {v}"),
            Err(e) => (e["code"].as_str().unwrap().to_owned(), e["detail"].clone()),
        }
    }

    fn window(&self, label: &str) -> Window {
        wait_for(|| self.app.get_webview_window(label))
            .unwrap_or_else(|| panic!("window {label} was not created"))
    }

    fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self.app.webview_windows().into_keys().collect();
        labels.sort();
        labels
    }

    /// Creates a workspace named `name` from `main`, which then shows it.
    fn create(&self, name: &str) -> Ws {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name).to_str().unwrap().to_owned();
        self.ok(
            "workspace_create",
            json!({ "parent": dir.path(), "name": name, "template": "Empty", "git": false, "gitignore": false }),
        );
        Ws { _dir: dir, path }
    }

    fn entry(&self, path: &str) -> Option<Value> {
        let list = self.ok("workspaces_list", json!({}));
        list.as_array()
            .unwrap()
            .iter()
            .find(|e| e["path"] == path)
            .cloned()
    }

    /// Waits until no window shows the workspace at `path`.
    fn closed(&self, path: &str) {
        wait_for(|| (self.entry(path).unwrap()["open"] == false).then_some(()))
            .unwrap_or_else(|| panic!("{path} is still open"));
    }
}

struct Ws {
    _dir: tempfile::TempDir,
    path: String,
}

/// Threads of this process, from the kernel's task info.
#[cfg(target_os = "macos")]
fn thread_count() -> usize {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: `info` is a writable `proc_taskinfo` of `size` bytes.
    let read = unsafe {
        libc::proc_pidinfo(
            std::process::id() as libc::c_int,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    assert_eq!(read, size, "proc_pidinfo failed");
    // SAFETY: the kernel filled all `size` bytes.
    unsafe { info.assume_init() }.pti_threadnum as usize
}

/// One test binary builds hundreds of apps; one that kept its engine runtime and file
/// watcher would add about a dozen threads each until the process hits the OS thread cap
/// and hangs. Other tests run alongside, so the bound leaves room for theirs.
#[cfg(target_os = "macos")]
#[test]
fn a_released_app_gives_back_its_runtime_and_watcher_threads() {
    const APPS: usize = 40;
    let before = thread_count();
    for _ in 0..APPS {
        let h = harness();
        let _ws = h.create("Shop");
    }
    let after = thread_count();
    assert!(
        after < before + APPS * 4,
        "{before} threads before {APPS} apps, {after} after"
    );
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

fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(5);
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

fn canonical(path: &str) -> PathBuf {
    dunce::canonicalize(Path::new(path)).unwrap()
}

fn tree_root(w: &Window) -> PathBuf {
    let tree = invoke(w, "workspace_tree", json!({})).unwrap();
    canonical(tree["root"].as_str().unwrap())
}

/// Payloads of `event` delivered to the listeners of window `w`.
fn on_window(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    seen
}

fn query_of(w: &Window) -> Vec<(String, String)> {
    w.url()
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

// ---------------------------------------------------------------- workspaces window

#[test]
fn ac30_l_window_open_workspaces_opens_one_window_on_the_given_path() {
    let h = harness();
    let path = "/w/shop & co/é";
    let before = h.labels();
    assert_eq!(
        h.ok("window_open_workspaces", json!({ "path": path })),
        Value::Null
    );
    let window = h.window("workspaces");
    assert!(window.url().unwrap().path().ends_with("index.html"));
    assert_eq!(
        query_of(&window),
        vec![
            ("view".to_owned(), "workspaces".to_owned()),
            ("path".to_owned(), path.to_owned())
        ]
    );
    assert_eq!(h.labels().len(), before.len() + 1);
}

#[test]
fn ac30_l_window_open_workspaces_without_a_path_only_names_the_view() {
    let h = harness();
    h.ok("window_open_workspaces", json!({ "path": null }));
    assert_eq!(
        query_of(&h.window("workspaces")),
        vec![("view".to_owned(), "workspaces".to_owned())]
    );
}

#[test]
fn ac30_l_a_second_window_open_workspaces_focuses_it_and_sends_only_it_the_path() {
    let h = harness();
    h.ok("window_open_workspaces", json!({ "path": null }));
    let window = h.window("workspaces");
    let labels = h.labels();
    let selected = on_window(&window, "workspaces://select");
    let elsewhere = on_window(&h.main, "workspaces://select");

    assert_eq!(
        h.ok("window_open_workspaces", json!({ "path": "/w/billing" })),
        Value::Null
    );
    assert_eq!(h.labels(), labels, "no second workspaces window");
    let got = wait_for(|| {
        let seen = selected.lock().unwrap().clone();
        (!seen.is_empty()).then_some(seen)
    });
    assert_eq!(got, Some(vec![json!({ "path": "/w/billing" })]));
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        elsewhere.lock().unwrap().is_empty(),
        "only the workspaces window"
    );
}

#[test]
fn ac30_l_the_workspaces_window_is_granted_only_the_workspaces_commands() {
    let h = harness();
    let ws = h.create("Shop");
    h.ok("window_open_workspaces", json!({ "path": ws.path }));
    let window = h.window("workspaces");
    let list = invoke(&window, "workspaces_list", json!({})).unwrap();
    assert_eq!(list[0]["path"], ws.path.as_str());
    assert_eq!(
        invoke(&window, "settings_get", json!({})).unwrap(),
        h.ok("settings_get", json!({}))
    );
    for (cmd, args) in [
        ("request_send", json!({ "tabId": "t", "request": {} })),
        ("secret_reveal", json!({ "scope": "Global", "key": "k" })),
        (
            "settings_set",
            json!({ "settings": {}, "expectedRevision": 0 }),
        ),
    ] {
        let e = invoke(&window, cmd, args).unwrap_err();
        assert!(
            e.as_str().is_some_and(|s| s.contains("not allowed")),
            "{cmd}: {e}"
        );
    }
}

// ---------------------------------------------------------------- workspaces_* commands

#[test]
fn ac30_l_workspaces_list_reports_name_open_and_missing_in_recent_order() {
    let h = harness();
    let a = h.create("Alpha");
    let b = h.create("Beta");
    h.closed(&a.path);
    let list = h.ok("workspaces_list", json!({}));
    assert_eq!(
        list,
        json!([
            { "path": b.path, "name": "Beta", "missing": false, "open": true },
            { "path": a.path, "name": "Alpha", "missing": false, "open": false },
        ])
    );
    drop(a);
    let gone = h.entry(list[1]["path"].as_str().unwrap()).unwrap();
    assert_eq!(gone["missing"], true, "{gone}");
}

#[test]
fn ac30_l_workspaces_info_describes_the_path_or_fails_with_not_found() {
    let h = harness();
    let ws = h.create("Shop");
    let info = h.ok("workspaces_info", json!({ "path": ws.path }));
    assert_eq!(info["path"], ws.path.as_str());
    assert_eq!(info["name"], "Shop");
    assert_eq!(info["open"], true);
    assert_eq!(info["request_count"], 0);

    let empty = tempfile::tempdir().unwrap();
    let (code, _) = h.err("workspaces_info", json!({ "path": empty.path() }));
    assert_eq!(code, "workspace.not_found");
}

#[test]
fn ac30_l_workspaces_rename_renames_the_live_workspace_or_rejects_a_blank_name() {
    let h = harness();
    let ws = h.create("Shop");
    let info = h.ok(
        "workspaces_rename",
        json!({ "path": ws.path, "name": " Shop 2 " }),
    );
    assert_eq!(info["name"], "Shop 2");
    let tree = h.ok("workspace_tree", json!({}));
    assert_eq!(tree["name"], "Shop 2", "the open window sees the new name");

    let (code, _) = h.err(
        "workspaces_rename",
        json!({ "path": ws.path, "name": "  " }),
    );
    assert_eq!(code, "workspace.invalid_name");
}

#[test]
fn ac30_l_workspaces_move_moves_open_and_closed_workspaces_and_keeps_error_codes() {
    let h = harness();
    let a = h.create("Alpha");
    let parent = tempfile::tempdir().unwrap();
    let taken = parent.path().join("taken");
    std::fs::create_dir(&taken).unwrap();
    let canonical = |p: &str| dunce::canonicalize(p).unwrap();

    // Open in this window: a refused move changes nothing, a move takes the window along.
    let (code, detail) = h.err("workspaces_move", json!({ "path": a.path, "to": taken }));
    assert_eq!(code, "workspace.move_target_exists");
    assert_eq!(detail["path"], taken.to_str().unwrap());
    assert_eq!(
        canonical(h.ok("workspace_tree", json!({}))["root"].as_str().unwrap()),
        canonical(&a.path)
    );
    let open_to = parent.path().join("alpha-open");
    let info = h.ok("workspaces_move", json!({ "path": a.path, "to": open_to }));
    assert_eq!(info["open"], true, "{info}");
    assert!(!std::path::Path::new(&a.path).exists());
    assert_eq!(
        canonical(h.ok("workspace_tree", json!({}))["root"].as_str().unwrap()),
        canonical(open_to.to_str().unwrap()),
        "the window follows the folder"
    );
    h.ok("workspaces_move", json!({ "path": open_to, "to": a.path }));

    let _b = h.create("Beta");
    h.closed(&a.path);
    let (code, _) = h.err("workspaces_move", json!({ "path": a.path, "to": taken }));
    assert_eq!(code, "workspace.move_target_exists");

    let to = parent.path().join("alpha");
    let info = h.ok("workspaces_move", json!({ "path": a.path, "to": to }));
    assert_eq!(info["name"], "Alpha");
    assert!(to.join("sendrook.yaml").is_file());
    let list = h.ok("workspaces_list", json!({}));
    assert_eq!(
        list[1]["path"],
        to.to_str().unwrap(),
        "replaced in place: {list}"
    );
}

#[test]
fn ac30_l_workspaces_set_default_env_sets_and_clears_or_rejects_a_foreign_id() {
    let h = harness();
    let ws = h.create("Shop");
    let revision = h.ok("env_list", json!({}))["revision"].clone();
    let created = h.ok(
        "env_create",
        json!({ "name": "Production", "expectedRevision": revision }),
    );
    let id = created["environments"][0]["id"].clone();

    let info = h.ok(
        "workspaces_set_default_env",
        json!({ "path": ws.path, "env": id }),
    );
    assert_eq!(info["default_env"], id);
    let yaml = std::fs::read_to_string(Path::new(&ws.path).join("sendrook.yaml")).unwrap();
    assert!(
        yaml.contains(&format!("default_env: {}", id.as_str().unwrap())),
        "{yaml}"
    );

    let info = h.ok(
        "workspaces_set_default_env",
        json!({ "path": ws.path, "env": null }),
    );
    assert_eq!(info["default_env"], Value::Null);

    let foreign = sendrook_model::Id::new().to_string();
    let (code, _) = h.err(
        "workspaces_set_default_env",
        json!({ "path": ws.path, "env": foreign }),
    );
    assert_eq!(code, "engine.not_found");
}

#[test]
fn ac30_l_workspaces_set_defaults_writes_the_workspace_request_settings() {
    let h = harness();
    let ws = h.create("Shop");
    let settings = json!({ "timeout_ms": 1234, "verify_tls": false });
    let info = h.ok(
        "workspaces_set_defaults",
        json!({ "path": ws.path, "settings": settings }),
    );
    assert_eq!(info["settings"], settings);
    let again = h.ok("workspaces_info", json!({ "path": ws.path }));
    assert_eq!(again["settings"], settings);

    let empty = tempfile::tempdir().unwrap();
    let (code, _) = h.err(
        "workspaces_set_defaults",
        json!({ "path": empty.path(), "settings": {} }),
    );
    assert_eq!(code, "workspace.not_recent");
}

#[test]
fn ac30_l_workspaces_commands_refuse_a_path_not_in_the_recent_list_and_change_nothing() {
    let h = harness();
    let lost = h.create("Lost");
    h.ok("workspaces_forget", json!({ "path": lost.path }));
    let manifest = Path::new(&lost.path).join("sendrook.yaml");
    let before = std::fs::read_to_string(&manifest).unwrap();
    let parent = tempfile::tempdir().unwrap();
    let to = parent.path().join("moved");
    let nowhere = Path::new(&lost.path).join("missing");
    for (cmd, args) in [
        (
            "workspaces_rename",
            json!({ "path": lost.path, "name": "X" }),
        ),
        ("workspaces_move", json!({ "path": lost.path, "to": to })),
        (
            "workspaces_set_default_env",
            json!({ "path": lost.path, "env": null }),
        ),
        (
            "workspaces_set_defaults",
            json!({ "path": lost.path, "settings": { "timeout_ms": 5 } }),
        ),
        (
            "workspaces_set_file_change",
            json!({ "path": lost.path, "policy": null }),
        ),
        (
            "workspaces_set_reload",
            json!({ "path": lost.path, "reload": false }),
        ),
        (
            "workspaces_relocate",
            json!({ "path": lost.path, "to": to }),
        ),
        ("workspaces_trash", json!({ "path": lost.path })),
        ("workspaces_reveal", json!({ "path": nowhere })),
    ] {
        let path = args["path"].as_str().unwrap().to_owned();
        let (code, detail) = h.err(cmd, args);
        assert_eq!(code, "workspace.not_recent", "{cmd}");
        assert_eq!(detail["path"], path.as_str(), "{cmd}");
    }
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), before);
    assert!(!to.exists());
    assert_eq!(h.entry(&lost.path), None, "not added back");
}

#[test]
fn ac30_l_workspaces_forget_drops_the_recent_entry_and_keeps_the_files() {
    let h = harness();
    let ws = h.create("Shop");
    assert_eq!(
        h.ok("workspaces_forget", json!({ "path": ws.path })),
        Value::Null
    );
    assert_eq!(h.entry(&ws.path), None);
    assert!(Path::new(&ws.path).join("sendrook.yaml").is_file());
}

#[test]
fn ac30_l_workspaces_relocate_replaces_the_entry_or_rejects_a_non_workspace() {
    let h = harness();
    let a = h.create("Alpha");
    let b = h.create("Beta");
    let plain = tempfile::tempdir().unwrap();
    let (code, _) = h.err(
        "workspaces_relocate",
        json!({ "path": a.path, "to": plain.path() }),
    );
    assert_eq!(code, "workspace.not_found");

    h.ok("workspaces_forget", json!({ "path": b.path }));
    let entry = h.ok(
        "workspaces_relocate",
        json!({ "path": a.path, "to": b.path }),
    );
    assert_eq!(entry["path"], b.path.as_str());
    assert_eq!(entry["name"], "Beta");
    let list = h.ok("workspaces_list", json!({}));
    let paths: Vec<&Value> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["path"])
        .collect();
    assert_eq!(paths, vec![&json!(b.path)], "{list}");
}

#[test]
fn ac30_l_workspaces_trash_refuses_an_open_workspace_and_needs_a_bin() {
    let h = harness();
    let a = h.create("Alpha");
    let (code, _) = h.err("workspaces_trash", json!({ "path": a.path }));
    assert_eq!(code, "workspace.in_use");

    let _b = h.create("Beta");
    h.closed(&a.path);
    let (code, detail) = h.err("workspaces_trash", json!({ "path": a.path }));
    assert_eq!(code, "workspace.trash_unavailable");
    assert_eq!(detail["path"], a.path.as_str());
    assert!(Path::new(&a.path).join("sendrook.yaml").is_file());
    assert!(h.entry(&a.path).is_some(), "still recent");
}

#[test]
fn ac30_l_workspaces_open_focuses_the_window_showing_the_root() {
    let h = harness();
    let ws = h.create("Shop");
    let labels = h.labels();
    assert_eq!(
        h.ok("workspaces_open", json!({ "path": ws.path })),
        Value::Null
    );
    assert_eq!(h.labels(), labels, "no new window");
}

#[test]
fn ac30_l_workspaces_open_opens_a_main_window_on_a_root_no_window_shows() {
    let h = harness();
    let a = h.create("Alpha");
    let _b = h.create("Beta");
    h.closed(&a.path);
    let labels = h.labels();
    h.ok("workspaces_open", json!({ "path": a.path }));
    let added: Vec<String> = h
        .labels()
        .into_iter()
        .filter(|l| !labels.contains(l))
        .collect();
    assert_eq!(added.len(), 1, "{added:?}");
    assert!(added[0].starts_with("workspace-"), "{added:?}");
    let window = h.window(&added[0]);
    assert_eq!(tree_root(&window), canonical(&a.path));
    assert_eq!(h.entry(&a.path).unwrap()["open"], true);

    let labels = h.labels();
    h.ok("workspaces_open", json!({ "path": a.path }));
    assert_eq!(
        h.labels(),
        labels,
        "the new window is focused, not duplicated"
    );

    let empty = tempfile::tempdir().unwrap();
    let (code, _) = h.err("workspaces_open", json!({ "path": empty.path() }));
    assert_eq!(code, "workspace.not_found");
}
