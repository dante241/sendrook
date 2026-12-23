//! Workspace `load-api` for the fixture server: collection `Load` → `Health` (`/ok`),
//! `Slow` (`/slow`), `Prompted` (`/ok?o={{order_id}}`); env `Staging` (selected,
//! `baseUrl` = server, prompt `order_id`) and env `Remote` (`baseUrl` on
//! `sendrook-remote.invalid`). The app opens it trusted in `main`, then a LoadTest window.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::m6b_server::{Server, serve};
use crate::support::*;

pub type Sink = std::sync::Arc<std::sync::Mutex<Vec<Value>>>;

pub const REMOTE_HOST: &str = "sendrook-remote.invalid";

/// The app on `MockRuntime`, its `main` window and its data folder.
pub struct AppFx {
    _app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    _data: tempfile::TempDir,
}

pub struct LoadFx {
    pub h: AppFx,
    pub srv: Server,
    pub dir: tempfile::TempDir,
    pub ws_id: Id,
    pub health: Id,
    pub slow: Id,
    pub prompted: Id,
    /// The LoadTest window of `load-api`.
    pub lt: Window,
}

impl LoadFx {
    /// The workspace root as the engine reports it (temp dirs may sit behind a link,
    /// like `/var` → `/private/var` on macOS).
    pub fn root(&self) -> PathBuf {
        dunce::canonicalize(self.dir.path())
            .unwrap()
            .join("load-api")
    }
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn req(root: &Path, file: &str, name: &str, url: &str) -> Id {
    let id = Id::new();
    let text = format!("id: {id}\nname: {name}\nmethod: GET\nurl: '{url}'\n");
    put(root, &format!("collections/load/{file}.req.yaml"), &text);
    id
}

fn env(root: &Path, file: &str, name: &str, vars: &str) -> Id {
    let id = Id::new();
    let text = format!("id: {id}\nname: {name}\nvariables:\n{vars}");
    put(root, &format!("environments/{file}.env.yaml"), &text);
    id
}

pub fn load_fx() -> LoadFx {
    load_fx_lang(None)
}

/// The fixture with `settings.json` holding `language` (none: default settings), written
/// before the app starts.
pub fn load_fx_lang(language: Option<&str>) -> LoadFx {
    let data = tempfile::tempdir().unwrap();
    if let Some(lang) = language {
        let settings = json!({ "language": lang }).to_string();
        fs::write(data.path().join("settings.json"), settings).unwrap();
    }
    let (app, main) = build_mock_app(data.path());
    let h = AppFx {
        _app: app,
        main,
        _data: data,
    };
    let srv = serve();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("load-api");
    let ws_id = Id::new();
    let ws = format!("id: {ws_id}\nname: load-api\nformat_version: 5\n");
    put(&root, "sendrook.yaml", &ws);
    let coll = format!("id: {}\nname: Load\n", Id::new());
    put(&root, "collections/load/_collection.yaml", &coll);
    let base = &srv.base;
    let staging = env(
        &root,
        "staging",
        "Staging",
        &format!(
            "- key: baseUrl\n  value: '{base}'\n- key: order_id\n  value: ''\n  prompt: true\n"
        ),
    );
    let remote = format!("- key: baseUrl\n  value: 'http://{REMOTE_HOST}'\n");
    env(&root, "remote", "Remote", &remote);
    put(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {staging}\n"),
    );
    let health = req(&root, "health", "Health", "{{baseUrl}}/ok");
    let slow = req(&root, "slow", "Slow", "{{baseUrl}}/slow");
    let prompted = req(
        &root,
        "prompted",
        "Prompted",
        "{{baseUrl}}/ok?o={{order_id}}",
    );
    let path = root.to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let lt = open_loadtest(&h.main, Some(health));
    LoadFx {
        h,
        srv,
        dir,
        ws_id,
        health,
        slow,
        prompted,
        lt,
    }
}

pub fn item(id: Id) -> Value {
    json!({ "kind": "item", "id": id })
}

/// Opens (or reuses) the LoadTest window of `from`'s engine on `target`.
pub fn open_loadtest(from: &Window, target: Option<Id>) -> Window {
    let open = json!({ "target": target.map(item), "section": "load", "monitor_id": null, "run_id": null });
    let label = ok(from, "window_open_load_test", json!({ "open": open }));
    let app = from.app_handle().clone();
    let label = label.as_str().unwrap().to_owned();
    wait_until(|| app.get_webview_window(&label).is_some());
    app.get_webview_window(&label).unwrap()
}

/// `LoadSpec` on env `Staging`.
pub fn spec(vus: &str, rps: &str, duration: &str, ramp_up: &str) -> Value {
    spec_on(vus, rps, duration, ramp_up, Some("Staging"))
}

pub fn spec_on(vus: &str, rps: &str, duration: &str, ramp_up: &str, env: Option<&str>) -> Value {
    json!({ "vus": vus, "rps": rps, "duration": duration, "ramp_up": ramp_up, "environment": env })
}

pub fn start(w: &Window, id: &str, target: Id, spec: Value) -> Result<Value, Value> {
    let args = json!({ "runId": id, "target": item(target), "spec": spec });
    invoke(w, "load_start", args)
}

pub fn code(e: &Value) -> &str {
    e["code"].as_str().unwrap_or_default()
}

fn is_end(v: &Value) -> bool {
    v.get("Completed").is_some() || v.get("Failed").is_some()
}

/// Waits (up to 30 s) for the end event, then 300 ms for strays; every event.
pub fn ended(events: &Sink) -> Vec<Value> {
    let at = Instant::now();
    while !events.lock().unwrap().iter().any(is_end) {
        assert!(at.elapsed() < Duration::from_secs(30), "no end event");
        thread::sleep(Duration::from_millis(20));
    }
    settled(events)
}

/// The events after 300 ms more (for "exactly n" / "none" checks).
pub fn settled(events: &Sink) -> Vec<Value> {
    thread::sleep(Duration::from_millis(300));
    events.lock().unwrap().clone()
}

/// Runs `{2, 4, 2s, 0}` on `Health` in the LoadTest window to the end; every event.
pub fn run_short(fx: &LoadFx) -> Vec<Value> {
    let id = run_id();
    let events = record(&fx.lt, &format!("load://{id}"));
    start(&fx.lt, &id, fx.health, spec("2", "4", "2s", "0")).unwrap();
    ended(&events)
}

/// The report of the `Completed` event.
pub fn report_of(events: &[Value]) -> Value {
    let end = events.iter().find_map(|e| e.get("Completed"));
    end.unwrap_or_else(|| panic!("no Completed: {events:?}"))
        .clone()
}
