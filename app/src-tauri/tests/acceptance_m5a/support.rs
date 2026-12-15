//! Harness of the script app suite: the interop suite's IPC helpers (re-exported), an
//! app handle kept for `response://` listeners, bounded waits (`eventually`) and live
//! per-window event sinks (`on_window`), the fixture server, and the parts of
//! `team-api` sent through IPC (collection `Team API` with its scripts, folder `Users` →
//! `Echo user`, environment `Development` selected in `local.yaml`, a `.git/` folder)
//! written in the on-disk layout of a temp folder.

#![allow(dead_code)]

#[path = "../acceptance_m4c/support.rs"]
mod m4c;
pub use m4c::*;

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    Auth, Body, Environment, Extra, Id, RawLang, Request, RequestSettings, Scripts, Variable,
    to_yaml,
};
use serde_json::Value;
use tauri::test::MockRuntime;
use tauri::{App, Listener};

pub const COLLECTION_PRE: &str = r#"pm.collectionVariables.set("calls", String(Number(pm.collectionVariables.get("calls")) + 1));"#;
pub const COLLECTION_POST: &str =
    r#"pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));"#;
pub const USERS_PRE: &str = r#"pm.variables.set("page", "2");"#;
pub const ECHO_PRE: &str = r#"pm.request.headers.add({key: "X-Trace", value: "t-" + pm.collectionVariables.get("calls")});"#;
pub const ECHO_POST: &str = concat!(
    "const res = pm.response.json();\n",
    "pm.test(\"echoes name\", () => pm.expect(res.json.name).to.eql(\"Sendrook\"));\n",
    "pm.test(\"status 200\", () => pm.response.to.have.status(200));\n",
    "pm.environment.set(\"lastUser\", res.json.name);\n",
    "console.log(\"lastUser =\", JSON.stringify(pm.environment.get(\"lastUser\")));",
);

// ---------------------------------------------------------------- app

pub struct AppFx {
    pub app: App<MockRuntime>,
    pub main: Window,
    _data: tempfile::TempDir,
}

pub fn app() -> AppFx {
    let data = tempfile::tempdir().unwrap();
    let (app, main) = build_mock_app(data.path());
    AppFx {
        app,
        main,
        _data: data,
    }
}

impl AppFx {
    /// Payloads emitted on `event` from now on.
    pub fn record(&self, event: &str) -> Arc<Mutex<Vec<Value>>> {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let events = sink.clone();
        self.app.listen_any(event, move |e| {
            events
                .lock()
                .unwrap()
                .push(serde_json::from_str(e.payload()).unwrap());
        });
        sink
    }
}

/// Waits up to 10 s for `pred` over the recorded payloads.
pub fn wait_for(sink: &Arc<Mutex<Vec<Value>>>, pred: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    for _ in 0..500 {
        let now = sink.lock().unwrap().clone();
        if pred(&now) {
            return now;
        }
        thread::sleep(Duration::from_millis(20));
    }
    sink.lock().unwrap().clone()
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

/// Events `event` delivered to `w`, from a listener confirmed live by a probe (probes
/// are not recorded).
pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    listen_live(w, event, move |v| store.lock().unwrap().push(v));
    Sink(sink)
}

// ---------------------------------------------------------------- server

fn read_request(stream: &mut TcpStream) -> (String, String, Vec<u8>) {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return (String::new(), String::new(), vec![]),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let length = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head_end + length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let mut first = head.lines().next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("").to_string();
    (method, target, buf[head_end..].to_vec())
}

/// `POST /echo` → `{"json": <body>, …}`, anything else `200 ok`; counts requests.
pub fn fixture_server() -> (String, Arc<Mutex<usize>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(Mutex::new(0));
    let seen = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let seen = seen.clone();
            thread::spawn(move || {
                let (method, target, body) = read_request(&mut stream);
                *seen.lock().unwrap() += 1;
                let body = if method == "POST" && target.starts_with("/echo") {
                    let json = String::from_utf8_lossy(&body).into_owned();
                    format!("{{\"json\":{json},\"args\":{{}},\"headers\":{{}}}}")
                } else {
                    "ok".to_string()
                };
                let bytes = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(bytes.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    (base, count)
}

// ---------------------------------------------------------------- team-api parts

fn var(key: &str, value: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

pub fn scripts(pre_request: &str, post_response: &str) -> Scripts {
    Scripts {
        pre_request: pre_request.into(),
        post_response: post_response.into(),
        ..Scripts::default()
    }
}

fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

pub struct TeamDir {
    pub dir: tempfile::TempDir,
    pub team: Id,
    pub echo: Id,
    pub hits: Arc<Mutex<usize>>,
}

impl TeamDir {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("team-api")
    }

    pub fn path(&self) -> String {
        self.root().to_string_lossy().into_owned()
    }

    pub fn hits(&self) -> usize {
        *self.hits.lock().unwrap()
    }
}

/// `team-api/` with `sendrook.yaml`, `Team API` → `Users` → `Echo user`, `Development`
/// selected and a `.git/` folder.
pub fn team_dir() -> TeamDir {
    let (base, hits) = fixture_server();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("team-api");
    let users = root.join("collections/team-api/users");
    fs::create_dir_all(&users).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(
        root.join("sendrook.yaml"),
        format!("id: {}\nname: team-api\nformat_version: 5\n", Id::new()),
    )
    .unwrap();
    let team = Id::new();
    fs::write(
        root.join("collections/team-api/_collection.yaml"),
        format!(
            "id: {team}\nname: Team API\n{}{}",
            nested(
                "variables",
                to_yaml(&vec![var("calls", "0", false)]).unwrap()
            ),
            nested(
                "scripts",
                to_yaml(&scripts(COLLECTION_PRE, COLLECTION_POST)).unwrap()
            ),
        ),
    )
    .unwrap();
    fs::write(
        users.join("_folder.yaml"),
        format!(
            "id: {}\nname: Users\n{}",
            Id::new(),
            nested("scripts", to_yaml(&scripts(USERS_PRE, "")).unwrap()),
        ),
    )
    .unwrap();
    let echo = Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "Echo user".into(),
        method: "POST".into(),
        url: "{{baseUrl}}/echo?page={{page}}".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::Raw {
            lang: RawLang::Json,
            text: r#"{"name":"Sendrook"}"#.into(),
            extra: Extra::new(),
        },
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: scripts(ECHO_PRE, ECHO_POST),
        extra: Extra::new(),
        assertions: vec![],
    };
    fs::write(users.join("echo-user.req.yaml"), to_yaml(&echo).unwrap()).unwrap();
    let dev = Environment {
        id: Id::new(),
        name: "Development".into(),
        color: None,
        variables: vec![
            var("baseUrl", &base, false),
            var("lastUser", "", false),
            var("token", "", true),
        ],
        extra: Extra::new(),
    };
    fs::create_dir_all(root.join("environments")).unwrap();
    fs::write(
        root.join("environments/development.env.yaml"),
        to_yaml(&dev).unwrap(),
    )
    .unwrap();
    fs::create_dir_all(root.join(".sendrook")).unwrap();
    fs::write(
        root.join(".sendrook/local.yaml"),
        format!("active_env: {}\n", dev.id),
    )
    .unwrap();
    TeamDir {
        dir,
        team,
        echo: echo.id,
        hits,
    }
}
