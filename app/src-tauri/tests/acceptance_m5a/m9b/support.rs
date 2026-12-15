//! Fixture of the mock app suite: a new workspace `Users` created through IPC in a temp
//! folder (bound to `main`), with `specs/users.yaml` written outside the app as
//! `MOCK_USERS` (the app cannot reach `sendrook_spec::fixture`, so the text is copied
//! verbatim), the API Design window opened from `main` on it, saved mocks put on a port
//! through `settings_set` (port 0, or a port a test listener already holds on
//! `127.0.0.1`), a small HTTP/1.1 client on `std::net::TcpStream`, live event sinks and
//! bounded waits.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::Manager;

pub use crate::support::{AppFx, Window, app, err, invoke, ok};

/// Upper bound of every wait (events, traffic records).
pub const WAIT: Duration = Duration::from_secs(5);

/// Bound of "the port is refused" after a stop or a close.
pub const REFUSED_WITHIN: Duration = Duration::from_secs(2);

/// Workspace-relative path of the fixture spec.
pub const USERS: &str = "specs/users.yaml";

/// `MOCK_USERS` of the shared fixture, verbatim.
pub const MOCK_USERS: &str = r#"openapi: 3.1.0
info:
  title: Users API
  version: 1.4.0
servers:
  - url: https://api.example.test/v1
paths:
  /users:
    get:
      operationId: listUsers
      summary: List users
      parameters:
        - name: page
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              schema:
                type: array
                items:
                  type: object
                  properties:
                    id:
                      type: integer
              example: [{id: 1, name: Ada}]
    post:
      operationId: createUser
      summary: Create user
      responses:
        '201':
          description: Created
          content:
            application/json:
              examples:
                ada:
                  value: {id: 7, name: Ada}
                bob:
                  value: {id: 8, name: Bob}
        '400':
          description: Bad request
          content:
            application/json:
              example: {code: bad}
  /users/me:
    get:
      operationId: getMe
      summary: Current user
      responses:
        '200':
          description: OK
          content:
            text/plain:
              example: me
  /users/{id}:
    parameters:
      - name: id
        in: path
        required: true
        schema:
          type: string
    get:
      operationId: getUser
      summary: Get user
      parameters:
        - name: X-Tenant
          in: header
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
          content:
            application/json:
              schema:
                type: object
                properties:
                  id:
                    type: integer
                  name:
                    type: string
    delete:
      operationId: deleteUser
      summary: Delete user
      responses:
        '204':
          description: Deleted
"#;

/// The app with workspace `Users` open in `main`, `specs/users.yaml` on disk and the API
/// Design window of its engine open on it.
pub struct MockFx {
    pub h: AppFx,
    pub root: PathBuf,
    pub label: String,
    pub design: Window,
    _dir: tempfile::TempDir,
}

pub fn fx() -> MockFx {
    let dir = tempfile::tempdir().unwrap();
    let h = app();
    ok(
        &h.main,
        "workspace_create",
        json!({ "parent": dir.path(), "name": "Users", "template": "Empty", "git": false, "gitignore": false }),
    );
    let mut made: Vec<PathBuf> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(made.len(), 1, "one workspace folder in {made:?}");
    let root = made.remove(0);
    let spec = root.join(USERS);
    fs::create_dir_all(spec.parent().unwrap()).unwrap();
    fs::write(&spec, MOCK_USERS).unwrap();

    let label = ok(
        &h.main,
        "window_open_api_design",
        json!({ "open": { "spec": USERS } }),
    );
    let label = label.as_str().unwrap().to_owned();
    let handle = h.app.handle().clone();
    let design = eventually(&format!("window {label}"), || {
        handle.get_webview_window(&label)
    });
    MockFx {
        h,
        root,
        label,
        design,
        _dir: dir,
    }
}

impl MockFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// `mock_server_create({path: "specs/users.yaml"})` from the API Design window.
    pub fn create_saved(&self) -> Value {
        ok(&self.design, "mock_server_create", json!({ "path": USERS }))
    }

    /// Puts saved mock `id` on `port` in the user settings through `settings_set`.
    pub fn set_saved_port(&self, id: &str, port: u16) {
        let snapshot = ok(self.main(), "settings_get", json!({}));
        let mut settings = snapshot["settings"].clone();
        let saved = settings["mock_servers"]
            .as_array_mut()
            .unwrap_or_else(|| panic!("no mock_servers in {snapshot}"));
        let entry = saved
            .iter_mut()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("no saved mock {id} in {snapshot}"));
        entry["port"] = json!(port);
        ok(
            self.main(),
            "settings_set",
            json!({ "settings": settings, "expectedRevision": snapshot["revision"] }),
        );
    }

    /// A saved mock of `specs/users.yaml` on port 0, started from the API Design window:
    /// its id and `MockInfo`.
    pub fn start_saved(&self) -> (String, Value) {
        let saved = self.create_saved();
        let id = saved["id"].as_str().unwrap().to_owned();
        self.set_saved_port(&id, 0);
        let info = ok(&self.design, "mock_start", json!({ "id": id }));
        assert_eq!(info["running"], true, "{info}");
        (id, info)
    }

    /// Opens the API Design window again from `main` and returns it (a new window once
    /// the first one is closed).
    pub fn open_design(&self) -> Window {
        let label = ok(
            self.main(),
            "window_open_api_design",
            json!({ "open": { "spec": USERS } }),
        );
        let label = label.as_str().unwrap().to_owned();
        let handle = self.h.app.handle().clone();
        eventually(&format!("window {label}"), || {
            handle.get_webview_window(&label)
        })
    }

    /// `mock_list` of the API Design window.
    pub fn mock_list(&self) -> Vec<Value> {
        ok(&self.design, "mock_list", json!({}))
            .as_array()
            .unwrap()
            .clone()
    }
}

/// A listener holding `127.0.0.1:<port>` (never `0.0.0.0`: macOS lets that bind overlap).
pub fn occupied() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// Port of a `MockInfo`.
pub fn port_of(info: &Value) -> u16 {
    u16::try_from(info["port"].as_u64().unwrap()).unwrap()
}

/// Status of `GET <path>` on `127.0.0.1:<port>` (one connection, `Connection: close`);
/// `None` when the connection is refused or no status line comes back.
pub fn get(port: u16, path: &str) -> Option<u16> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let head =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).ok()?;
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    text.lines().next()?.split_whitespace().nth(1)?.parse().ok()
}

/// Whether a connection to `127.0.0.1:<port>` is refused.
pub fn refused(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)).is_err()
}

/// Waits (≤ [`REFUSED_WITHIN`]) until `127.0.0.1:<port>` refuses connections.
pub fn wait_refused(port: u16) {
    let until = Instant::now() + REFUSED_WITHIN;
    while !refused(port) {
        assert!(
            Instant::now() < until,
            "port {port} still accepts connections after {REFUSED_WITHIN:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Polls `f` until it yields a value (≤ 5 s).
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

/// Whether `w` is still bound to an engine. MockRuntime keeps a destroyed window
/// registered, so a closed window is one whose commands no longer find its binding.
pub fn bound(w: &Window) -> bool {
    invoke(w, "env_list", json!({})).is_ok()
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        eventually(&format!("{what} in {:?}", self.all()), || {
            self.all().into_iter().find(|v| pred(v))
        })
    }
}

/// Events `event` delivered to `w`, from a listener confirmed live by a probe (probes
/// are not recorded).
pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    crate::support::listen_live(w, event, move |v| store.lock().unwrap().push(v));
    Sink(sink)
}
