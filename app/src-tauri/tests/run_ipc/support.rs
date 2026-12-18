//! Fixtures of the run IPC suite: the interop app harness (re-exported), a local server
//! that records the path of every request on arrival, workspace `shop-api` written to a
//! temp folder (collection `Shop`, env `Staging` selected), a Runner window on `Shop`,
//! and window-targeted event recording.

#![allow(dead_code)]

#[path = "../acceptance_m4c/support.rs"]
mod m4c;
pub use m4c::*;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;

// ---------------------------------------------------------------- server

/// Paths of the requests the server received, in arrival order.
#[derive(Clone, Default)]
pub struct Server {
    pub base: String,
    paths: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn paths(&self) -> Vec<String> {
        self.paths.lock().unwrap().clone()
    }
}

fn respond(path: &str) -> (u16, String) {
    match path {
        "/slow" => {
            thread::sleep(Duration::from_millis(1200));
            (200, "{}".into())
        }
        "/json" => (200, r#"{"json":{"id":7,"name":"Ann"},"price":12.5}"#.into()),
        "/orders/missing" => (404, r#"{"error":"not found"}"#.into()),
        p if p.starts_with("/status/") => {
            let n = p["/status/".len()..].parse().unwrap_or(200);
            (n, format!(r#"{{"code":{n}}}"#))
        }
        p if p.starts_with("/orders/") => (200, format!(r#"{{"id":"{}"}}"#, &p[8..])),
        _ => (404, "{}".into()),
    }
}

pub fn server() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let srv = Server {
        base: format!("http://{}", listener.local_addr().unwrap()),
        paths: Arc::default(),
    };
    let paths = srv.paths.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let paths = paths.clone();
            thread::spawn(move || {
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
                paths.lock().unwrap().push(path.clone());
                let (status, body) = respond(&path);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    srv
}

// ---------------------------------------------------------------- workspace

/// `shop-api`: `Shop` (variables `id` = `A1`, `code` = `200`) → `Get json` (bearer token
/// `s3cret`), `Status`, `Slow`, `Scripted` (post-script), `Prompted`; env `Staging`
/// (`baseUrl`, `order_id` prompt with default `A1`) selected.
pub struct Shop {
    pub dir: tempfile::TempDir,
    pub shop: Id,
    pub get_json: Id,
    pub status: Id,
    pub slow: Id,
    pub scripted: Id,
    pub prompted: Id,
}

impl Shop {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("shop-api")
    }
}

/// Writes `rel` under `root` (parents created).
fn put(root: &Path, rel: &str, text: String) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes GET request `name` (`<file>.req.yaml` in `Shop`) with YAML `more`; its id.
fn req(root: &Path, file: &str, name: &str, url: &str, more: &str) -> Id {
    let id = Id::new();
    let text = format!("id: {id}\nname: {name}\nmethod: GET\nurl: '{url}'\n{more}");
    put(root, &format!("collections/shop/{file}.req.yaml"), text);
    id
}

pub fn shop(srv: &Server) -> Shop {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop-api");
    let ws = format!("id: {}\nname: shop-api\nformat_version: 5\n", Id::new());
    put(&root, "sendrook.yaml", ws);
    let shop = Id::new();
    let vars = "variables:\n- key: id\n  value: A1\n- key: code\n  value: '200'\n";
    put(
        &root,
        "collections/shop/_collection.yaml",
        format!("id: {shop}\nname: Shop\n{vars}"),
    );
    let bearer = "auth:\n  type: bearer\n  token: s3cret\n";
    let check = r#"pm.test("s", () => pm.expect(pm.response.code).to.equal(200));"#;
    let script = format!("scripts:\n  post_response: '{check}'\n");
    let env = Id::new();
    let base = &srv.base;
    put(
        &root,
        "environments/staging.env.yaml",
        format!(
            "id: {env}\nname: Staging\nvariables:\n- key: baseUrl\n  value: '{base}'\n\
             - key: expected_status\n  value: '200'\n\
             - key: order_id\n  value: A1\n  prompt: true\n"
        ),
    );
    put(
        &root,
        ".sendrook/local.yaml",
        format!("active_env: {env}\n"),
    );
    Shop {
        shop,
        get_json: req(&root, "get-json", "Get json", "{{baseUrl}}/json", bearer),
        status: req(&root, "status", "Status", "{{baseUrl}}/status/{{code}}", ""),
        slow: req(&root, "slow", "Slow", "{{baseUrl}}/slow", ""),
        scripted: req(&root, "scripted", "Scripted", "{{baseUrl}}/json", &script),
        prompted: req(
            &root,
            "prompted",
            "Prompted",
            "{{baseUrl}}/orders/{{order_id}}",
            "",
        ),
        dir,
    }
}

// ---------------------------------------------------------------- app

/// The app with `shop-api` open in `main` (trusted when `trust`, else trust revoked:
/// state unknown, like a copy at another path), and a Runner window
/// on `Shop` opened from `main` through `window_open_runner`.
pub struct Fx {
    pub h: Harness,
    pub srv: Server,
    pub ws: Shop,
    pub runner: Window,
}

pub fn fx(trust: bool) -> Fx {
    let h = harness();
    let srv = server();
    let ws = shop(&srv);
    let path = ws.root().to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    let decision = if trust { "trust" } else { "revoke" };
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": decision }),
    );
    let runner = open_runner(&h.main, &ws.shop);
    Fx { h, srv, ws, runner }
}

/// Opens (or retargets) the Runner of `from`'s engine on item `target`.
pub fn open_runner(from: &Window, target: &Id) -> Window {
    let target = json!({ "kind": "item", "id": target });
    let label = ok(from, "window_open_runner", json!({ "target": target }));
    let label = label.as_str().unwrap();
    from.app_handle().get_webview_window(label).unwrap()
}

/// A fresh opaque run id, UUID-shaped like the UI's `newTabId()`.
pub fn run_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        t as u32,
        n & 0xffff,
        n & 0xfff,
        t & 0xfff,
        t
    )
}

/// `RunStartOptions` with the active env, no delay, no data and no answers.
pub fn options(requests: &[&Id], iterations: u32) -> Value {
    json!({
        "environment": "active", "iterations": iterations, "delay_ms": 0,
        "stop_on_failure": false, "requests": requests, "data_path": null,
        "prompt_answers": {}, "remember": false,
    })
}

pub fn start_args(run_id: &str, target: &Id, options: Value) -> Value {
    json!({ "runId": run_id, "target": { "kind": "item", "id": target }, "options": options })
}

/// Payloads of `event` delivered to window `w` (window-targeted listeners).
pub fn record(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let events = sink.clone();
    listen_live(w, event, move |v| events.lock().unwrap().push(v));
    sink
}

/// Upper bound of [`eventually`] and [`Sink::wait`].
pub const WAIT: Duration = Duration::from_secs(5);

/// Polls `f` until it yields a value (≤ [`WAIT`]).
pub fn eventually<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ [`WAIT`]) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        eventually(&format!("{what} in {:?}", self.all()), || {
            self.all().into_iter().find(|v| pred(v))
        })
    }
}

/// [`record`] as a [`Sink`].
pub fn on_window(w: &Window, event: &str) -> Sink {
    Sink(record(w, event))
}

pub fn is_terminal(v: &Value) -> bool {
    v.get("Completed").is_some() || v.get("Failed").is_some()
}

/// Waits up to 20 s for a terminal `RunProgress`, then 300 ms more for strays.
pub fn finished(events: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
    wait_until(|| events.lock().unwrap().iter().any(is_terminal));
    thread::sleep(Duration::from_millis(300));
    events.lock().unwrap().clone()
}

/// Polls `pred` every 20 ms for up to 20 s; panics when it never holds.
pub fn wait_until(pred: impl Fn() -> bool) {
    for _ in 0..1000 {
        if pred() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("condition not reached in 20 s");
}
