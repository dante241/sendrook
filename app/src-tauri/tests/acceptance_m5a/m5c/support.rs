//! Harness of the runner app clauses: the script suite's IPC helpers (re-exported), a local
//! server that records every request path before it answers (`/status/<n>`, `/json`,
//! `/slow` after 1.2 s), and the `shop-api` parts the runner sends, written in the on-disk
//! layout of a temp folder (collection `Shop` → `Get json`, `Status`, `Slow`, `Scripted`,
//! `Prompted`; environment `Staging` with `baseUrl` and the prompt variable `order_id`,
//! selected in `local.yaml`). Opened through IPC then trusted; a copy elsewhere is not.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    Auth, Body, Environment, EnvironmentSelection, Extra, Id, Request, RequestSettings,
    RunStartOptions, RunTarget, Scripts, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::{Listener, Manager};

pub use crate::support::*;

pub const SCRIPTED_POST: &str = r#"pm.test("s", () => pm.expect(pm.response.code).to.equal(200));"#;

// ---------------------------------------------------------------- server

#[derive(Clone, Default)]
pub struct Paths(Arc<Mutex<Vec<String>>>);

impl Paths {
    pub fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// Waits (up to 10 s) until a request on `path` arrived.
    pub fn wait_for(&self, path: &str) {
        let start = Instant::now();
        while !self.all().iter().any(|p| p == path) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "no request on {path}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

pub fn shop_server() -> (String, Paths) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let paths = Paths::default();
    let seen = paths.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let seen = seen.clone();
            thread::spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                seen.0.lock().unwrap().push(path.clone());
                if path == "/slow" {
                    thread::sleep(Duration::from_millis(1200));
                }
                let (status, body) = match path.strip_prefix("/status/") {
                    Some(n) => (n.to_string(), format!(r#"{{"code":{n}}}"#)),
                    None => ("200".into(), r#"{"json":{"id":7}}"#.into()),
                };
                let reply = format!(
                    "HTTP/1.1 {status} S\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    (base, paths)
}

// ---------------------------------------------------------------- shop-api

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

fn request(name: &str, url: &str, post: &str) -> Request {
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
        scripts: Scripts {
            post_response: post.into(),
            ..Scripts::default()
        },
        extra: Extra::new(),
        assertions: vec![],
    }
}

fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub struct ShopDir {
    pub dir: tempfile::TempDir,
    pub paths: Paths,
    pub shop: Id,
    pub get_json: Id,
    pub status: Id,
    pub slow: Id,
    pub scripted: Id,
    pub prompted: Id,
}

impl ShopDir {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("shop-api")
    }

    /// A copy of the workspace in another folder of the same temp dir (not trusted).
    pub fn copy(&self) -> PathBuf {
        let to = self.dir.path().join("clone").join("shop-api");
        copy_dir(&self.root(), &to);
        to
    }
}

pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn shop_dir() -> ShopDir {
    let (base, paths) = shop_server();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop-api");
    write(
        &root,
        "sendrook.yaml",
        &format!(
            "id: {}\nname: shop-api\nformat_version: 5\norder:\n- shop\n",
            Id::new()
        ),
    );
    let shop = Id::new();
    write(
        &root,
        "collections/shop/_collection.yaml",
        &format!(
            "id: {shop}\nname: Shop\n{}order:\n- get-json\n- status\n- slow\n- scripted\n- prompted\n",
            nested(
                "variables",
                to_yaml(&vec![var("code", "200", false)]).unwrap()
            ),
        ),
    );
    let get_json = request("Get json", "{{baseUrl}}/json", "");
    let status = request("Status", "{{baseUrl}}/status/{{code}}", "");
    let slow = request("Slow", "{{baseUrl}}/slow", "");
    let scripted = request("Scripted", "{{baseUrl}}/json", SCRIPTED_POST);
    let prompted = request("Prompted", "{{baseUrl}}/status/{{order_id}}", "");
    for (slug, r) in [
        ("get-json", &get_json),
        ("status", &status),
        ("slow", &slow),
        ("scripted", &scripted),
        ("prompted", &prompted),
    ] {
        write(
            &root,
            &format!("collections/shop/{slug}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    let staging = Environment {
        id: Id::new(),
        name: "Staging".into(),
        color: None,
        variables: vec![var("baseUrl", &base, false), var("order_id", "200", true)],
        extra: Extra::new(),
    };
    write(
        &root,
        "environments/staging.env.yaml",
        &to_yaml(&staging).unwrap(),
    );
    write(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", staging.id),
    );
    ShopDir {
        dir,
        paths,
        shop,
        get_json: get_json.id,
        status: status.id,
        slow: slow.id,
        scripted: scripted.id,
        prompted: prompted.id,
    }
}

/// Opens `path` in window `w`, trusted when `trust`.
pub fn open(w: &Window, path: &Path, trust: bool) {
    ok(w, "workspace_open", json!({ "path": path }));
    if trust {
        ok(w, "workspace_trust_set", json!({ "decision": "trust" }));
    }
}

// ---------------------------------------------------------------- runner windows

pub fn target(id: Id) -> Value {
    serde_json::to_value(RunTarget::Item(id)).unwrap()
}

/// Opens the runner of `from`'s workspace on `id`; returns its label.
pub fn open_runner(from: &Window, id: Id) -> String {
    let label = ok(from, "window_open_runner", json!({ "target": target(id) }));
    label.as_str().expect("a label").to_string()
}

pub fn window(h: &AppFx, label: &str) -> Window {
    let start = Instant::now();
    loop {
        if let Some(w) = h.app.get_webview_window(label) {
            return w;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "window {label} was not created"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Waits (up to 5 s) until window `w` is closed. MockRuntime never unregisters a
/// destroyed window, so a closed window is one whose commands no longer find its engine.
pub fn gone(w: &Window) -> bool {
    let start = Instant::now();
    while invoke(w, "env_list", json!({})).is_ok() {
        if start.elapsed() > Duration::from_secs(5) {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

pub fn is_runner_label(label: &str) -> bool {
    label.strip_prefix("runner-").is_some_and(|u| {
        u.len() == 26
            && u.chars()
                .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
    })
}

/// Payloads of `event` delivered to the listeners of window `w`.
pub fn on_window(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    sink
}

/// A fresh opaque run id, as the UI makes one.
pub fn run_id() -> String {
    format!("run-{}", Id::new())
}

pub fn options(requests: &[Id], iterations: u32) -> RunStartOptions {
    RunStartOptions {
        environment: EnvironmentSelection::Active,
        iterations,
        delay_ms: 0,
        stop_on_failure: false,
        requests: requests.to_vec(),
        data_path: None,
        prompt_answers: Default::default(),
        remember: false,
    }
}

/// `run_start` from `w` after listening on `run://<id>`; the call result and the events.
pub fn start(
    w: &Window,
    id: &str,
    target_id: Id,
    opts: &RunStartOptions,
) -> (Result<Value, Value>, Arc<Mutex<Vec<Value>>>) {
    let events = on_window(w, &format!("run://{id}"));
    let r = invoke(
        w,
        "run_start",
        json!({ "runId": id, "target": target(target_id), "options": opts }),
    );
    (r, events)
}

pub fn is_end(v: &Value) -> bool {
    v.get("Completed").is_some() || v.get("Failed").is_some()
}

/// Waits (up to 30 s) for the `Completed` / `Failed` event; returns every event.
pub fn finished(events: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
    let start = Instant::now();
    loop {
        let now = events.lock().unwrap().clone();
        if now.iter().any(is_end) {
            thread::sleep(Duration::from_millis(100));
            return events.lock().unwrap().clone();
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no end event: {now:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn code(e: &Value) -> String {
    e["code"].as_str().unwrap_or_default().to_string()
}

/// The main window with `shop-api` open and trusted, and a runner on `Shop`.
pub struct RunnerFx {
    pub h: AppFx,
    pub shop: ShopDir,
    pub runner: Window,
    pub label: String,
}

pub fn runner_fx() -> RunnerFx {
    let h = app();
    let shop = shop_dir();
    open(&h.main, &shop.root(), true);
    let label = open_runner(&h.main, shop.shop);
    let runner = window(&h, &label);
    RunnerFx {
        h,
        shop,
        runner,
        label,
    }
}
