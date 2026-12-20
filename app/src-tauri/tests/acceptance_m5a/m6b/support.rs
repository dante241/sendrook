//! Builder of the automation app fixture ("Fixture chung"): the self-contained server of
//! `server.rs`, the `ops-api` workspace in the on-disk layout of a temp folder (collections
//! `Team API` → `Health`, folder `Orders` → `List orders`; `Auth` → `Me`; `Prompts` →
//! `Prompted`; `Waits` → `Slow` (GET `/slow`, the target that keeps a run waiting);
//! environments `Staging` (selected, prompt `order_id`), `Production`, `Remote`; no
//! secret), the app on `MockRuntime` with `ops-api` open and trusted in its
//! main window, and the `nightly` / `health` / `spike` values as IPC JSON.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, Body, Environment, Extra, Id, Request,
    RequestSettings, Scripts, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Manager};

pub use super::server::{Server, serve};
pub use crate::m5c::support::{gone, invoke, on_window, open};
pub use crate::support::{Window, allow, build_mock_app, err, ok, permissions, read};

pub const REMOTE_HOST: &str = "sendrook-remote.invalid";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn var(key: &str, value: &str, prompt: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn status_200() -> Assertion {
    Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }
}

fn request(name: &str, url: &str, assert_200: bool) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Scripts::default(),
        extra: Extra::new(),
        assertions: if assert_200 {
            vec![status_200()]
        } else {
            vec![]
        },
    }
}

fn env(name: &str, variables: Vec<Variable>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        color: None,
        variables,
        extra: Extra::new(),
    }
}

/// `ops-api` on disk.
pub struct OpsDir {
    pub dir: tempfile::TempDir,
    pub ws_id: Id,
    pub team: Id,
    pub health: Id,
    pub orders: Id,
    pub list_orders: Id,
    pub auth: Id,
    pub me: Id,
    pub prompts: Id,
    pub prompted: Id,
    pub waits: Id,
    pub slow: Id,
    pub staging: Id,
    pub production: Id,
    pub remote: Id,
}

impl OpsDir {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("ops-api")
    }

    pub fn root_str(&self) -> String {
        self.root().to_string_lossy().into_owned()
    }
}

/// Writes `ops-api` for a server at `base`.
pub fn ops_dir(base: &str) -> OpsDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ops-api");
    let ws_id = Id::new();
    write(
        &root,
        "sendrook.yaml",
        &format!("id: {ws_id}\nname: ops-api\nformat_version: 5\n"),
    );
    let (team, orders, auth, prompts) = (Id::new(), Id::new(), Id::new(), Id::new());
    write(
        &root,
        "collections/team-api/_collection.yaml",
        &format!("id: {team}\nname: Team API\n"),
    );
    let health = request("Health", "{{baseUrl}}/ok", true);
    write(
        &root,
        "collections/team-api/health.req.yaml",
        &to_yaml(&health).unwrap(),
    );
    write(
        &root,
        "collections/team-api/orders/_folder.yaml",
        &format!("id: {orders}\nname: Orders\n"),
    );
    let list = request("List orders", "{{baseUrl}}/ok", false);
    write(
        &root,
        "collections/team-api/orders/list-orders.req.yaml",
        &to_yaml(&list).unwrap(),
    );
    write(
        &root,
        "collections/auth/_collection.yaml",
        &format!("id: {auth}\nname: Auth\n"),
    );
    let me = request("Me", "{{baseUrl}}/status/500", true);
    write(
        &root,
        "collections/auth/me.req.yaml",
        &to_yaml(&me).unwrap(),
    );
    write(
        &root,
        "collections/prompts/_collection.yaml",
        &format!("id: {prompts}\nname: Prompts\n"),
    );
    let prompted = request("Prompted", "{{baseUrl}}/ok?o={{order_id}}", false);
    write(
        &root,
        "collections/prompts/prompted.req.yaml",
        &to_yaml(&prompted).unwrap(),
    );
    let waits = Id::new();
    write(
        &root,
        "collections/waits/_collection.yaml",
        &format!("id: {waits}\nname: Waits\n"),
    );
    let slow = request("Slow", "{{baseUrl}}/slow", false);
    write(
        &root,
        "collections/waits/slow.req.yaml",
        &to_yaml(&slow).unwrap(),
    );
    let staging = env(
        "Staging",
        vec![var("baseUrl", base, false), var("order_id", "", true)],
    );
    let production = env("Production", vec![var("baseUrl", base, false)]);
    let remote = env(
        "Remote",
        vec![var("baseUrl", &format!("http://{REMOTE_HOST}"), false)],
    );
    for e in [&staging, &production, &remote] {
        let file = format!("environments/{}.env.yaml", e.name.to_lowercase());
        write(&root, &file, &to_yaml(e).unwrap());
    }
    write(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", staging.id),
    );
    OpsDir {
        dir,
        ws_id,
        team,
        health: health.id,
        orders,
        list_orders: list.id,
        auth,
        me: me.id,
        prompts,
        prompted: prompted.id,
        waits,
        slow: slow.id,
        staging: staging.id,
        production: production.id,
        remote: remote.id,
    }
}

/// The app with `ops-api` open and trusted in `main`.
pub struct OpsFx {
    pub app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    pub main: Window,
    pub ws: OpsDir,
    pub server: Server,
    pub data: tempfile::TempDir,
    /// Label of the LoadTest window `lt()` opened.
    lt: std::sync::OnceLock<String>,
}

/// The fixture with `settings.json` holding `language` (none: default settings), written
/// before the app starts.
pub fn ops_fx_lang(language: Option<&str>) -> OpsFx {
    let data = tempfile::tempdir().unwrap();
    if let Some(lang) = language {
        fs::write(
            data.path().join("settings.json"),
            json!({ "language": lang }).to_string(),
        )
        .unwrap();
    }
    let (app, main) = build_mock_app(data.path());
    let server = serve();
    let ws = ops_dir(&server.base);
    open(&main, &ws.root(), true);
    OpsFx {
        app,
        main,
        ws,
        server,
        data,
        lt: std::sync::OnceLock::new(),
    }
}

pub fn ops_fx() -> OpsFx {
    ops_fx_lang(None)
}

/// Waits (up to 5 s) for window `label`.
pub fn window_of(app: &App<MockRuntime>, label: &str) -> Window {
    let start = Instant::now();
    loop {
        if let Some(w) = app.get_webview_window(label) {
            return w;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "no window {label}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Labels of the open `loadtest-*` windows.
pub fn loadtest_labels(app: &App<MockRuntime>) -> Vec<String> {
    let mut all: Vec<String> = app
        .webview_windows()
        .into_keys()
        .filter(|l| l.starts_with("loadtest-"))
        .collect();
    all.sort();
    all
}

pub fn is_loadtest_label(label: &str) -> bool {
    label.strip_prefix("loadtest-").is_some_and(|u| {
        u.len() == 26
            && u.chars()
                .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
    })
}

pub fn item(id: Id) -> Value {
    json!({ "kind": "item", "id": id })
}

/// `LoadTestOpen` for `target` and `section` (`load` / `monitors`).
pub fn open_arg(target: Option<Id>, section: &str) -> Value {
    json!({ "target": target.map(item), "section": section, "monitor_id": null, "run_id": null })
}

/// Opens the LoadTest window of `from`'s workspace; returns its label.
pub fn open_loadtest(from: &Window, target: Option<Id>, section: &str) -> String {
    let label = ok(
        from,
        "window_open_load_test",
        json!({ "open": open_arg(target, section) }),
    );
    label.as_str().expect("a label").to_owned()
}

pub fn spec(vus: &str, rps: &str, duration: &str, ramp_up: &str, env: Option<&str>) -> Value {
    json!({ "vus": vus, "rps": rps, "duration": duration, "ramp_up": ramp_up, "environment": env })
}

/// A fresh opaque run id, as the UI makes one.
pub fn run_id() -> String {
    format!("load-{}", Id::new())
}

impl OpsFx {
    /// The LoadTest window of `ops-api` on `target`.
    pub fn loadtest(&self, target: Option<Id>) -> Window {
        let label = open_loadtest(&self.main, target, "load");
        window_of(&self.app, &label)
    }

    pub fn nightly(&self) -> Value {
        json!({
            "id": Id::new(), "workspace_id": self.ws.ws_id, "root": self.ws.root_str(),
            "name": "Nightly smoke", "target": item(self.ws.team), "target_path": "team-api",
            "environment": "Staging", "schedule": { "kind": "cron", "expr": "0 2 * * *" },
            "notify": true, "enabled": false, "mute_until_ms": null,
        })
    }

    pub fn health(&self) -> Value {
        json!({
            "id": Id::new(), "workspace_id": self.ws.ws_id, "root": self.ws.root_str(),
            "name": "Health check", "target": item(self.ws.me), "target_path": "auth/me.req.yaml",
            "environment": "Production", "schedule": { "kind": "interval", "minutes": 15 },
            "notify": true, "enabled": true, "mute_until_ms": null,
        })
    }

    pub fn spike(&self) -> Value {
        json!({
            "id": Id::new(), "workspace_id": self.ws.ws_id, "root": self.ws.root_str(),
            "name": "Checkout spike", "target": item(self.ws.orders),
            "target_path": "team-api/orders",
            "spec": spec("50", "200", "2m", "30s", Some("Staging")),
        })
    }

    /// The LoadTest window of `ops-api`, opened from `main` on first use: the monitor and
    /// run history commands are granted to LoadTest windows only.
    pub fn lt(&self) -> Window {
        let label = self
            .lt
            .get_or_init(|| open_loadtest(&self.main, None, "load"));
        window_of(&self.app, label)
    }

    /// Saves `monitor` through IPC from the LoadTest window; returns it as stored.
    pub fn save_monitor(&self, monitor: &Value) -> Value {
        ok(&self.lt(), "monitor_save", json!({ "monitor": monitor }))
    }
}

/// `code` of an IPC error value.
pub fn code(e: &Value) -> String {
    e["code"].as_str().unwrap_or_default().to_owned()
}

/// Waits up to 1 s more and returns the recorded payloads (for "exactly n" checks).
pub fn settled(sink: &std::sync::Arc<std::sync::Mutex<Vec<Value>>>) -> Vec<Value> {
    thread::sleep(Duration::from_millis(300));
    sink.lock().unwrap().clone()
}
