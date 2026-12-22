//! AC-21–AC-23: `sendrook mock` in a temp workspace (`sendrook init`, `specs/users.yaml`
//! = `MOCK_USERS`; scenario E written as files: collection `Users API` linked to the
//! spec with examples `page 1`, `201 Created`, `up`). The binary runs with HOME and the
//! data folders in temp dirs and `SENDROOK_SECRET_STORE=none`; its stdout is read line
//! by line, the port taken from the `listening` line.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    Auth, Body, Example, ExampleBody, ExampleResponse, Extra, HttpVersion, Id, KeyValue, Request,
    RequestKind, RequestSettings, to_yaml,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// `MOCK_USERS` of the shared fixture, verbatim (`sendrook-spec` is not a dependency of
/// this crate).
macro_rules! mock_users {
    () => {
        r#"openapi: 3.1.0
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
"#
    };
}

const MOCK_USERS: &str = mock_users!();
/// `MOCK_USERS` plus `GET /pets` (6 operations).
const MOCK_USERS_V2: &str = concat!(
    mock_users!(),
    r#"  /pets:
    get:
      operationId: listPets
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
"#
);
/// `MOCK_USERS` plus an unclosed flow sequence (`spec.syntax`).
const MOCK_USERS_BROKEN: &str = concat!(mock_users!(), "  /broken: [\n");

const USERS: &str = "specs/users.yaml";
const WAIT: Duration = Duration::from_secs(5);
const BUDGET: Duration = Duration::from_secs(2);
/// Held by every test that needs the fixed default port 4010.
static PORT_LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------- workspace

struct Ws {
    tmp: TempDir,
    home: TempDir,
    root: PathBuf,
    collection: Id,
}

impl Ws {
    /// `sendrook init users-api` with `specs/users.yaml` = `MOCK_USERS`.
    fn new() -> Ws {
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let ws = Ws {
            root: tmp.path().join("users-api"),
            tmp,
            home,
            collection: Id::new(),
        };
        let out = ws
            .command()
            .current_dir(ws.tmp.path())
            .args(["init", "users-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        ws.put(USERS, MOCK_USERS);
        ws
    }

    /// `new` plus scenario E.
    fn scenario_e() -> Ws {
        let ws = Ws::new();
        ws.write_e();
        ws
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn write_e(&self) {
        let dir = "collections/users-api";
        self.put(
            &format!("{dir}/_collection.yaml"),
            &format!(
                "id: {}\nname: Users API\nopenapi:\n  spec: {USERS}\n",
                self.collection
            ),
        );
        let list = request(
            "List users",
            "GET",
            "{{baseUrl}}/users",
            vec![kv("page", "1")],
            vec![],
        );
        let create = request("Create user", "POST", "{{baseUrl}}/users", vec![], vec![]);
        let health = request(
            "Health",
            "GET",
            "{{baseUrl}}/health",
            vec![],
            vec![kv("X-Probe", "on"), kv("Authorization", "Bearer x")],
        );
        let examples = [
            (
                &list,
                "list-users",
                "page-1",
                "page 1",
                200,
                "application/json",
                r#"[{"id":1,"name":"Page One"}]"#,
            ),
            (
                &create,
                "create-user",
                "201-created",
                "201 Created",
                201,
                "application/json",
                r#"{"id":9,"name":"Saved"}"#,
            ),
            (&health, "health", "up", "up", 200, "text/plain", "ok"),
        ];
        for (req, stem, slug, name, status, ctype, body) in examples {
            self.put(&format!("{dir}/{stem}.req.yaml"), &to_yaml(req).unwrap());
            let body_rel = format!("{dir}/{stem}.{slug}.example.body");
            self.put(&body_rel, body);
            let example = Example {
                id: Id::new(),
                request_id: req.id,
                name: name.into(),
                response: ExampleResponse {
                    status,
                    reason: String::new(),
                    version: HttpVersion::Http11,
                    headers: vec![("Content-Type".into(), ctype.into())],
                    body: ExampleBody::File { path: body_rel },
                    extra: Extra::new(),
                },
                extra: Extra::new(),
            };
            self.put(
                &format!("{dir}/{stem}.{slug}.example.yaml"),
                &to_yaml(&example).unwrap(),
            );
        }
    }

    /// The binary with HOME and the XDG / AppData folders inside the fixture.
    fn command(&self) -> Command {
        let home = self.home.path();
        let mut cmd = Command::new(assert_cmd::cargo::cargo_bin("sendrook"));
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", home.join("sendrook-data"))
            .current_dir(&self.root);
        cmd
    }

    /// `sendrook mock <args>` run to its end (start errors exit at once).
    fn run(&self, args: &[&str]) -> Output {
        let mut child = self
            .command()
            .arg("mock")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().ok();
                panic!("sendrook mock {args:?} still running after 60 s");
            }
            thread::sleep(Duration::from_millis(50));
        }
        child.wait_with_output().unwrap()
    }

    /// `sendrook mock <args>` left running.
    fn spawn(&self, args: &[&str]) -> Live {
        let mut child = self
            .command()
            .arg("mock")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { return };
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        Live { child, lines }
    }
}

fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Extra::new(),
    }
}

fn request(
    name: &str,
    method: &str,
    url: &str,
    params: Vec<KeyValue>,
    headers: Vec<KeyValue>,
) -> Request {
    Request {
        kind: RequestKind::Http,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params,
        path_params: vec![],
        headers,
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Default::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// stdout and stderr of `out` together.
fn all(out: &Output) -> String {
    format!("{}\n{}", text(&out.stdout), text(&out.stderr))
}

// ---------------------------------------------------------------- running binary

struct Live {
    child: Child,
    lines: Receiver<String>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl Live {
    /// The next stdout line within `budget`.
    fn line(&self, budget: Duration) -> Option<String> {
        self.lines.recv_timeout(budget).ok()
    }

    /// The next stdout line matching `pred` within `budget`.
    fn line_where(&self, budget: Duration, pred: impl Fn(&str) -> bool) -> Option<String> {
        let deadline = Instant::now() + budget;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).ok()?;
            if pred(&line) {
                return Some(line);
            }
        }
    }

    /// The next JSON line whose `event` is `event`.
    fn event(&self, budget: Duration, event: &str) -> Option<Value> {
        let line = self.line_where(budget, |l| {
            serde_json::from_str::<Value>(l).is_ok_and(|v| v["event"] == event)
        })?;
        Some(serde_json::from_str(&line).unwrap())
    }

    /// The first line as JSON (`--format json`) and the port of its `url`.
    fn listening(&self) -> (Value, u16) {
        let line = self
            .line(Duration::from_secs(30))
            .expect("no listening line");
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line}"));
        let url = v["url"].as_str().unwrap_or_default();
        let port = loopback_port(url).unwrap_or_else(|| panic!("bad url in {line}"));
        (v, port)
    }

    /// The first line (human format) and the port of the url in it.
    fn listening_human(&self) -> (String, u16) {
        let line = self
            .line(Duration::from_secs(30))
            .expect("no listening line");
        let port = url_in(&line)
            .and_then(|u| loopback_port(&u))
            .unwrap_or_else(|| panic!("no url in {line}"));
        (line, port)
    }

    /// Sends SIGINT; the exit code once the process ends (within `WAIT`).
    #[cfg(unix)]
    fn interrupt(&mut self) -> Option<i32> {
        let status = Command::new("kill")
            .args(["-INT", &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s.code();
            }
            assert!(Instant::now() < deadline, "still running after SIGINT");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// `http://127.0.0.1:<digits>` inside `line`.
fn url_in(line: &str) -> Option<String> {
    let start = line.find("http://127.0.0.1:")?;
    let rest = &line[start + "http://127.0.0.1:".len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then(|| format!("http://127.0.0.1:{digits}"))
}

/// The port of exactly `http://127.0.0.1:<port>`.
fn loopback_port(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

// ---------------------------------------------------------------- HTTP/1.1 client

struct Reply {
    status: u16,
    body: Vec<u8>,
}

/// One request on its own connection (`Connection: close`), read to the end.
fn http(port: u16, method: &str, target: &str, headers: &[(&str, &str)]) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("Connection: close\r\n\r\n");
    s.write_all(req.as_bytes()).unwrap();
    let mut raw = vec![];
    s.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("no header end");
    let head = text(&raw[..split]);
    let mut body = raw[split + 4..].to_vec();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad head {head}"));
    let chunked = head.lines().any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    if chunked {
        body = dechunk(&body);
    }
    Reply { status, body }
}

fn dechunk(mut raw: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    while let Some(i) = raw.windows(2).position(|w| w == b"\r\n") {
        let size = text(&raw[..i]);
        let size = usize::from_str_radix(size.split(';').next().unwrap().trim(), 16).unwrap_or(0);
        raw = &raw[i + 2..];
        if size == 0 {
            break;
        }
        out.extend_from_slice(&raw[..size]);
        raw = &raw[size + 2..];
    }
    out
}

fn get(port: u16, target: &str) -> Reply {
    http(port, "GET", target, &[])
}

/// Whether connecting to the port is refused within `BUDGET`.
#[cfg(unix)]
fn refused(port: u16) -> bool {
    let deadline = Instant::now() + BUDGET;
    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn statuses(port: u16) -> Vec<u16> {
    (0..20).map(|_| get(port, "/v1/users").status).collect()
}

/// `specs/users.yaml` on a free port, JSON Lines.
const JSON: [&str; 5] = [USERS, "--port", "0", "--format", "json"];

// ---------------------------------------------------------------- AC-21

#[test]
fn ac21_a_json_listening_line() {
    let ws = Ws::new();
    let live = ws.spawn(&JSON);
    let (v, port) = live.listening();
    // AC-21.a: `{"schema":"sendrook.mock/1","event":"listening","url":…,"operations":5,"examples":0,"warnings":[]}`.
    assert_eq!(
        v,
        json!({
            "schema": "sendrook.mock/1",
            "event": "listening",
            "url": format!("http://127.0.0.1:{port}"),
            "operations": 5,
            "examples": 0,
            "warnings": []
        })
    );
}

#[test]
fn ac21_b_json_hit_line_per_request() {
    let ws = Ws::new();
    let live = ws.spawn(&JSON);
    let (_, port) = live.listening();
    assert_eq!(get(port, "/v1/users").status, 200);
    let hit = live.event(WAIT, "hit").expect("no hit line");
    assert_eq!(hit["schema"], "sendrook.mock/1");
    assert_eq!(hit["method"], "GET");
    assert_eq!(hit["path"], "/v1/users");
    assert_eq!(hit["status"], 200);
    assert_eq!(hit["source"], json!({"kind": "spec_example"}));
}

#[cfg(unix)]
#[test]
fn ac21_c_sigint_prints_stopped_and_exits_0() {
    let ws = Ws::new();
    let mut live = ws.spawn(&JSON);
    let (_, port) = live.listening();
    let code = live.interrupt();
    let mut last = None;
    while let Some(line) = live.line(Duration::from_millis(500)) {
        last = Some(line);
    }
    let last: Value = serde_json::from_str(&last.expect("no line after SIGINT")).unwrap();
    assert_eq!(
        last,
        json!({"schema": "sendrook.mock/1", "event": "stopped"})
    );
    assert_eq!(code, Some(0));
    assert!(refused(port), "port still open");
}

#[test]
fn ac21_d_human_lines_and_vi_listening_differs() {
    let ws = Ws::new();
    let live = ws.spawn(&[USERS, "--port", "0"]);
    let (en, port) = live.listening_human();
    assert!(en.contains(&format!("http://127.0.0.1:{port}")), "{en}");
    get(port, "/v1/users");
    let hit = live.line(WAIT).expect("no hit line");
    for part in ["GET", "/v1/users", "200"] {
        assert!(hit.contains(part), "{part} not in {hit}");
    }
    drop(live);
    let vi_live = ws.spawn(&[USERS, "--port", "0", "--lang", "vi"]);
    let (vi, vi_port) = vi_live.listening_human();
    let normalize =
        |line: &str, port: u16| line.replace(&format!("http://127.0.0.1:{port}"), "<url>");
    assert_ne!(normalize(&vi, vi_port), normalize(&en, port));
}

// ---------------------------------------------------------------- AC-22

#[test]
fn ac22_a_latency_and_error_rate_flags() {
    let ws = Ws::new();
    let slow = ws.spawn(&[USERS, "--port", "0", "--format", "json", "--latency", "200"]);
    let (_, port) = slow.listening();
    get(port, "/v1/users");
    let hit = slow.event(WAIT, "hit").expect("no hit");
    assert!(hit["ms"].as_u64().unwrap_or_default() >= 200, "{hit}");
    drop(slow);
    let failing = ws.spawn(&[
        USERS,
        "--port",
        "0",
        "--format",
        "json",
        "--error-rate",
        "100",
    ]);
    let (_, port) = failing.listening();
    assert_eq!(get(port, "/v1/users").status, 500);
    drop(failing);
    let pct = ws.spawn(&[
        USERS,
        "--port",
        "0",
        "--format",
        "json",
        "--error-rate",
        "5%",
    ]);
    let (v, _) = pct.listening();
    assert_eq!(v["event"], "listening");
}

#[test]
fn ac22_b_seed_repeats_the_status_sequence() {
    let ws = Ws::new();
    let args = [
        USERS,
        "--port",
        "0",
        "--format",
        "json",
        "--seed",
        "7",
        "--error-rate",
        "50",
    ];
    let first = {
        let live = ws.spawn(&args);
        let (_, port) = live.listening();
        statuses(port)
    };
    let second = {
        let live = ws.spawn(&args);
        let (_, port) = live.listening();
        statuses(port)
    };
    assert_eq!(first, second);
}

#[test]
fn ac22_c_collection_by_name_or_id_adds_its_examples() {
    let ws = Ws::scenario_e();
    let id = ws.collection.to_string();
    for collection in ["Users API", id.as_str()] {
        let live = ws.spawn(&[
            USERS,
            "--port",
            "0",
            "--format",
            "json",
            "--collection",
            collection,
        ]);
        let (v, _) = live.listening();
        assert_eq!(v["examples"], 3, "{collection}: {v}");
    }
}

#[test]
fn ac22_d_default_port_taken_exits_2_with_a_json_error() {
    let _lock = PORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _hold = TcpListener::bind("127.0.0.1:4010");
    let ws = Ws::new();
    let out = ws.run(&[USERS, "--format", "json"]);
    assert_eq!(out.status.code(), Some(2), "{}", all(&out));
    let error = text(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["event"] == "error")
        .unwrap_or_else(|| panic!("no error line: {}", all(&out)));
    assert_eq!(error["schema"], "sendrook.mock/1");
    assert_eq!(error["error"]["code"], "mock.port_in_use");
    assert_eq!(error["error"]["args"]["port"], "4010");
}

#[test]
fn ac22_e_start_errors_exit_2_with_their_code() {
    let ws = Ws::new();
    ws.put("specs/broken.yaml", MOCK_USERS_BROKEN);
    ws.put("other/users.yaml", MOCK_USERS);
    let cases: [(&[&str], &[&str]); 6] = [
        (&["specs/missing.yaml"], &["spec.not_found"]),
        (&["specs/broken.yaml"], &["spec.syntax"]),
        (&["other/users.yaml"], &["spec.path_invalid"]),
        (
            &[USERS, "--latency", "-1"],
            &["mock.invalid_knobs", "latency_ms"],
        ),
        (
            &[USERS, "--error-rate", "abc"],
            &["mock.invalid_knobs", "error_rate"],
        ),
        (&["--collection", "nope"], &["engine.not_found", "nope"]),
    ];
    for (args, wants) in cases {
        let mut full = args.to_vec();
        full.extend(["--port", "0", "--format", "json"]);
        let out = ws.run(&full);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", all(&out));
        for want in wants {
            assert!(
                all(&out).contains(want),
                "{args:?}: {want} not in {}",
                all(&out)
            );
        }
    }
}

#[test]
fn ac22_f_host_flag_is_rejected_by_clap() {
    let ws = Ws::new();
    let out = ws.run(&[
        USERS, "--port", "0", "--format", "json", "--host", "0.0.0.0",
    ]);
    assert_eq!(out.status.code(), Some(2), "{}", all(&out));
    assert!(!text(&out.stdout).contains("listening"), "{}", all(&out));
}

#[test]
fn ac22_g_collection_only_mock_serves_examples() {
    let ws = Ws::scenario_e();
    let live = ws.spawn(&[
        "--collection",
        "Users API",
        "--port",
        "0",
        "--format",
        "json",
    ]);
    let (v, port) = live.listening();
    assert_eq!(
        (v["operations"].clone(), v["examples"].clone()),
        (json!(0), json!(3))
    );
    let up = http(port, "GET", "/health", &[("X-Probe", "on")]);
    assert_eq!((up.status, up.body.as_slice()), (200, b"ok".as_slice()));
    assert_eq!(get(port, "/users/42").status, 404);
    drop(live);
    let out = ws.run(&[]);
    assert_eq!(out.status.code(), Some(2), "{}", all(&out));
}

// ---------------------------------------------------------------- AC-23

/// A running JSON mock of `specs/users.yaml` with the watcher settled.
fn watched(ws: &Ws, args: &[&str]) -> (Live, u16) {
    let live = ws.spawn(args);
    let port = if args.contains(&"json") {
        live.listening().1
    } else {
        live.listening_human().1
    };
    thread::sleep(Duration::from_millis(500));
    (live, port)
}

#[test]
fn ac23_a_outside_write_prints_a_reload_line() {
    let ws = Ws::new();
    let (live, port) = watched(&ws, &JSON);
    ws.put(USERS, MOCK_USERS_V2);
    let reload = live
        .event(BUDGET, "reload")
        .expect("no reload line within 2 s");
    assert_eq!(
        reload,
        json!({"schema": "sendrook.mock/1", "event": "reload", "operations": 6, "examples": 0, "error": null})
    );
    assert_eq!(get(port, "/v1/pets").status, 200);
}

#[test]
fn ac23_b_broken_spec_reload_line_has_the_error() {
    let ws = Ws::new();
    let (live, port) = watched(&ws, &JSON);
    ws.put(USERS, MOCK_USERS_BROKEN);
    let reload = live
        .event(BUDGET, "reload")
        .expect("no reload line within 2 s");
    assert_eq!(reload["error"]["code"], "spec.syntax");
    assert_eq!(get(port, "/v1/users").status, 200);
}

#[test]
fn ac23_c_human_reload_lines() {
    let ws = Ws::new();
    let (live, _port) = watched(&ws, &[USERS, "--port", "0"]);
    ws.put(USERS, MOCK_USERS_V2);
    let ok = live.line(BUDGET).expect("no reload line");
    assert!(ok.contains('6'), "{ok}");
    ws.put(USERS, MOCK_USERS_BROKEN);
    let failed = live.line(BUDGET).expect("no reload-failed line");
    // `cli-mock-reload-failed {error}` with the en text of `spec.syntax`.
    assert!(failed.contains("Syntax error at line"), "{failed}");
}
