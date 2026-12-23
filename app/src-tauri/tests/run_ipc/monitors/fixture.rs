//! Workspace `mon-api` for the fixture server: collection `Auth` → `Me` (`/status/500`,
//! asserts status 200, so it fails), `Health` (`/status/200`), `Slow` (`/slow`) on the
//! suite's server (`support::server`); env `Production`
//! (selected, `baseUrl` = server). The app opens it trusted in `main`, then its LoadTest
//! window `lt` (the monitor and run history commands are granted there); the scheduler
//! notifies through a recording `Notifier`. `mon_api` + `settings_with` build the same
//! workspace and a stored monitor for apps that start without it open.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_app::AppState;
use sendrook_app::monitors::Notifier;
use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

use crate::support::*;

pub const MIN: u64 = 60_000;
pub type Sink = Arc<Mutex<Vec<Value>>>;

#[derive(Default)]
pub struct Recorded(Mutex<Vec<(String, String)>>);

impl Notifier for Recorded {
    fn notify(&self, title: &str, body: &str) {
        let note = (title.to_owned(), body.to_owned());
        self.0.lock().unwrap().push(note);
    }
}

pub struct MonFx {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    pub lt: Window,
    _srv: Server,
    pub dir: tempfile::TempDir,
    pub me: Id,
    pub health: Id,
    pub slow: Id,
    pub notes: Arc<Recorded>,
    /// The app's data folder (`settings.json`).
    pub data: tempfile::TempDir,
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn req(root: &Path, file: &str, name: &str, url: &str, assert_200: bool) -> Id {
    let id = Id::new();
    let mut text = format!("id: {id}\nname: {name}\nmethod: GET\nurl: '{url}'\n");
    if assert_200 {
        text.push_str("assertions:\n- target:\n    kind: status\n  op: eq\n  expected: '200'\n");
    }
    put(root, &format!("collections/auth/{file}.req.yaml"), &text);
    id
}

/// Writes workspace `name` under `dir`; its root and id.
pub fn workspace(dir: &Path, name: &str) -> (PathBuf, Id) {
    let (root, id) = (dir.join(name), Id::new());
    let text = format!("id: {id}\nname: {name}\nformat_version: 5\n");
    put(&root, "sendrook.yaml", &text);
    (root, id)
}

/// Workspace `mon-api` on disk (not opened).
pub struct MonApi {
    pub root: PathBuf,
    pub ws_id: Id,
    pub me: Id,
    pub health: Id,
    pub slow: Id,
}

/// Writes `mon-api` under `dir` with `baseUrl` = `base`.
pub fn mon_api(dir: &Path, base: &str) -> MonApi {
    let (root, ws_id) = workspace(dir, "mon-api");
    let coll = format!("id: {}\nname: Auth\n", Id::new());
    put(&root, "collections/auth/_collection.yaml", &coll);
    let env = Id::new();
    let vars = format!("- key: baseUrl\n  value: '{base}'\n");
    let text = format!("id: {env}\nname: Production\nvariables:\n{vars}");
    put(&root, "environments/production.env.yaml", &text);
    put(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {env}\n"),
    );
    MonApi {
        me: req(&root, "me", "Me", "{{baseUrl}}/status/500", true),
        health: req(&root, "health", "Health", "{{baseUrl}}/status/200", false),
        slow: req(&root, "slow", "Slow", "{{baseUrl}}/slow", false),
        root,
        ws_id,
    }
}

/// Monitor `Health check` of `me` every 15 min on `Production`, as stored JSON.
fn monitor_json(me: Id, ws_id: Id, root: &str) -> Value {
    json!({
        "id": Id::new(), "workspace_id": ws_id, "root": root,
        "name": "Health check", "target": { "kind": "item", "id": me },
        "target_path": "auth/me.req.yaml", "environment": "Production",
        "schedule": { "kind": "interval", "minutes": 15 },
        "notify": true, "enabled": true, "mute_until_ms": null,
    })
}

impl MonApi {
    /// `Health check` of this workspace as `settings.json` holds it.
    pub fn monitor(&self) -> Value {
        let root = dunce::canonicalize(&self.root).unwrap();
        monitor_json(self.me, self.ws_id, &root.to_string_lossy())
    }
}

/// Writes `settings.json` holding `monitors` into data folder `data` (before the app
/// starts).
pub fn settings_with(data: &Path, monitors: &[Value]) {
    let text = json!({ "monitors": monitors }).to_string();
    fs::write(data.join("settings.json"), text).unwrap();
}

/// Installs a recording notifier on `app`'s scheduler.
pub fn record_notes(app: &App<MockRuntime>) -> Arc<Recorded> {
    let notes = Arc::new(Recorded::default());
    app.state::<AppState>().monitors.set_notifier(notes.clone());
    notes
}

pub fn fire_on(app: &App<MockRuntime>, now: u64) -> Vec<Id> {
    let handle = app.handle().clone();
    tauri::async_runtime::block_on(async move {
        let state = handle.state::<AppState>();
        state.monitors.fire_due(&handle, now).await
    })
}

pub fn next_on(app: &App<MockRuntime>, m: &Value) -> Option<u64> {
    app.state::<AppState>().monitors.next_of(id(m))
}

pub fn mon_fx() -> MonFx {
    mon_fx_lang(None)
}

/// The fixture with `settings.json` holding `language` (none: default settings).
pub fn mon_fx_lang(language: Option<&str>) -> MonFx {
    let data = tempfile::tempdir().unwrap();
    if let Some(lang) = language {
        let settings = json!({ "language": lang }).to_string();
        fs::write(data.path().join("settings.json"), settings).unwrap();
    }
    let (app, main) = build_mock_app(data.path());
    let srv = server();
    let dir = tempfile::tempdir().unwrap();
    let api = mon_api(dir.path(), &srv.base);
    let lt = open_trusted(&main, &api.root);
    let notes = record_notes(&app);
    MonFx {
        app,
        main,
        lt,
        _srv: srv,
        dir,
        me: api.me,
        health: api.health,
        slow: api.slow,
        notes,
        data,
    }
}

/// Opens `root` in `main`, trusts it and returns its LoadTest window.
pub fn open_trusted(main: &Window, root: &Path) -> Window {
    let path = root.to_string_lossy().into_owned();
    ok(main, "workspace_open", json!({ "path": path }));
    ok(main, "workspace_trust_set", json!({ "decision": "trust" }));
    loadtest_of(main)
}

/// The LoadTest window of `from`'s workspace (opened or reused).
pub fn loadtest_of(from: &Window) -> Window {
    let open = json!({ "target": null, "section": "load", "monitor_id": null, "run_id": null });
    let label = ok(from, "window_open_load_test", json!({ "open": open }));
    let (app, label) = (
        from.app_handle().clone(),
        label.as_str().unwrap().to_owned(),
    );
    wait_until(|| app.get_webview_window(&label).is_some());
    app.get_webview_window(&label).unwrap()
}

/// A second workspace `other-api` in its own main window; that window and its LoadTest
/// window.
pub fn other(fx: &MonFx) -> (Window, Window) {
    let (root, _) = workspace(fx.dir.path(), "other-api");
    let target = json!({ "type": "workspace", "path": root });
    let opened = ok(&fx.main, "window_open", json!({ "target": target }));
    let (app, label) = (
        fx.app.handle().clone(),
        opened["label"].as_str().unwrap().to_owned(),
    );
    wait_until(|| app.get_webview_window(&label).is_some());
    let w2 = app.get_webview_window(&label).unwrap();
    ok(&w2, "workspace_trust_set", json!({ "decision": "trust" }));
    let lt2 = loadtest_of(&w2);
    (w2, lt2)
}

impl MonFx {
    /// Monitor `Health check` of `me` every 15 min on `Production`, as IPC JSON.
    pub fn monitor(&self) -> Value {
        monitor_json(self.me, Id::new(), "")
    }

    /// Saves `m` from the LoadTest window; returns it as stored.
    pub fn save(&self, m: &Value) -> Value {
        ok(&self.lt, "monitor_save", json!({ "monitor": m }))
    }

    /// Saves `monitor()` changed by `edit`; returns it and the time it was scheduled from.
    pub fn saved(&self, edit: impl FnOnce(&mut Value)) -> (Value, u64) {
        let mut m = self.monitor();
        edit(&mut m);
        let m = self.save(&m);
        let now0 = self.next_of(&m).map_or(0, |n| n - 15 * MIN);
        (m, now0)
    }

    pub fn next_of(&self, m: &Value) -> Option<u64> {
        next_on(&self.app, m)
    }

    pub fn fire(&self, now: u64) -> Vec<Id> {
        fire_on(&self.app, now)
    }

    /// Recorded runs of `m`, newest first.
    pub fn runs(&self, m: &Value) -> Vec<Value> {
        let q = json!({ "query": { "monitor_id": m["id"], "kind": null, "limit": 0 } });
        ok(&self.lt, "run_history_list", q)
            .as_array()
            .unwrap()
            .clone()
    }

    pub fn notes(&self) -> Vec<(String, String)> {
        self.notes.all()
    }
}

impl Recorded {
    pub fn all(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().clone()
    }
}

pub fn id(v: &Value) -> Id {
    serde_json::from_value(v["id"].clone()).unwrap()
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// The payloads after 300 ms more (for "exactly n" / "none" checks).
pub fn settled(sink: &Sink) -> Vec<Value> {
    thread::sleep(Duration::from_millis(300));
    sink.lock().unwrap().clone()
}

pub fn code(e: &Value) -> &str {
    e["code"].as_str().unwrap_or_default()
}
