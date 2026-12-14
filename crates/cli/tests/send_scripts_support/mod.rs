//! The fixture server and the `team-api` parts `sendrook send` runs scripts for. The
//! workspace is made with `sendrook init` (a workspace created on this machine is
//! trusted), then the collection, folder, requests and environment files are written in
//! the on-disk layout; a copy of it elsewhere is untrusted. Every run of the binary has
//! `SENDROOK_DATA_DIR` (user settings, trust) and HOME inside the fixture's temp folders.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_model::{
    Auth, Body, Environment, Extra, Id, RawLang, Request, RequestSettings, Scripts, Variable,
    to_yaml,
};
use tempfile::TempDir;

pub const ECHO_FILE: &str = "collections/team-api/users/echo-user.req.yaml";
pub const MISSING_FILE: &str = "collections/team-api/missing.req.yaml";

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
pub const MISSING_POST: &str = r#"pm.test("found", () => pm.response.to.have.status(200));"#;

/// The script-free `Tools` collection the `--format json` requests live in.
pub const TOOLS_DIR: &str = "collections/tools";
pub const PING_TEST: &str = "ping < ok & \"fast\"";
/// The plain (not secret) `Development` value `Get customer` sends as `X-Token`.
pub const PLAIN_TOKEN: &str = "t-plain";
/// What `GET /binary` answers: not valid UTF-8.
pub const BINARY_BODY: [u8; 2] = [0x00, 0xff];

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

fn reply(status: &str, body: &str) -> Vec<u8> {
    reply_bytes(status, body.as_bytes())
}

fn reply_bytes(status: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// `POST /echo` → `{"json": <body>, ...}` (the body echoed as is), `GET /status/404` → 404,
/// `GET /binary` → [`BINARY_BODY`], anything else `200 ok`.
pub fn fixture_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            thread::spawn(move || {
                let (method, target, body) = read_request(&mut stream);
                let path = target.split('?').next().unwrap_or("");
                let bytes = match (method.as_str(), path) {
                    ("POST", "/echo") => {
                        let json = String::from_utf8_lossy(&body).into_owned();
                        let json = if json.trim().is_empty() {
                            "null".into()
                        } else {
                            json
                        };
                        reply(
                            "200 OK",
                            &format!("{{\"json\":{json},\"args\":{{}},\"headers\":{{}}}}"),
                        )
                    }
                    ("GET", "/status/404") => reply("404 Not Found", ""),
                    ("GET", "/binary") => reply_bytes("200 OK", &BINARY_BODY),
                    _ => reply("200 OK", "ok"),
                };
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
            });
        }
    });
    base
}

/// A server that never answers: each request it reads is reported on the receiver,
/// then the connection is held open.
pub fn slow_server() -> (String, Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let tx = tx.clone();
            thread::spawn(move || {
                read_request(&mut stream);
                let _ = tx.send(());
                thread::sleep(Duration::from_secs(60));
                drop(stream);
            });
        }
    });
    (base, rx)
}

/// A base URL nothing listens on.
pub fn closed_base() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

// ---------------------------------------------------------------- model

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

fn scripts(pre_request: &str, post_response: &str) -> Scripts {
    Scripts {
        pre_request: pre_request.into(),
        post_response: post_response.into(),
        ..Scripts::default()
    }
}

fn request(name: &str, method: &str, url: &str, body: Body, s: Scripts) -> Request {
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
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: s,
        extra: Extra::new(),
        assertions: vec![],
    }
}

/// `key:` followed by the YAML text `value` indented under it.
fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

// ---------------------------------------------------------------- fixture

pub struct Fixture {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub base: String,
}

impl Fixture {
    /// `sendrook init team-api`, then the scripted `Team API` files and `Development`.
    pub fn new() -> Fixture {
        let base = fixture_server();
        let tmp = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fx = Fixture {
            root: tmp.path().join("team-api"),
            tmp,
            home,
            base,
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "team-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        fx.write_files();
        fx
    }

    fn write_files(&self) {
        let team = self.root.join("collections/team-api");
        let users = team.join("users");
        fs::create_dir_all(&users).unwrap();
        fs::write(
            team.join("_collection.yaml"),
            format!(
                "id: {}\nname: Team API\n{}{}",
                Id::new(),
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
        let echo = request(
            "Echo user",
            "POST",
            "{{baseUrl}}/echo?page={{page}}",
            Body::Raw {
                lang: RawLang::Json,
                text: r#"{"name":"Sendrook"}"#.into(),
                extra: Extra::new(),
            },
            scripts(ECHO_PRE, ECHO_POST),
        );
        fs::write(users.join("echo-user.req.yaml"), to_yaml(&echo).unwrap()).unwrap();
        let missing = request(
            "Missing",
            "GET",
            "{{baseUrl}}/status/404",
            Body::None,
            scripts("", MISSING_POST),
        );
        fs::write(team.join("missing.req.yaml"), to_yaml(&missing).unwrap()).unwrap();

        let envs = self.root.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let dev = Environment {
            id: Id::new(),
            name: "Development".into(),
            color: None,
            variables: vec![
                var("baseUrl", &self.base, false),
                var("lastUser", "", false),
                var("token", "", true),
                var("plain", PLAIN_TOKEN, false),
            ],
            extra: Extra::new(),
        };
        fs::write(envs.join("development.env.yaml"), to_yaml(&dev).unwrap()).unwrap();
        fs::create_dir_all(self.root.join(".git")).unwrap();
    }

    /// A copy of the workspace in another folder (not trusted).
    pub fn untrusted_copy(&self) -> PathBuf {
        let to = self.tmp.path().join("clone");
        copy_dir(&self.root, &to);
        to
    }

    /// `request` as `<file>` of the script-free `Tools` collection; returns its path.
    pub fn tool(&self, file: &str, request: Request) -> PathBuf {
        let dir = self.root.join(TOOLS_DIR);
        if !dir.is_dir() {
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("_collection.yaml"),
                format!("id: {}\nname: Tools\n", Id::new()),
            )
            .unwrap();
        }
        let path = dir.join(file);
        fs::write(&path, to_yaml(&request).unwrap()).unwrap();
        path
    }

    /// `Ping`: `GET /ping` (answers `ok`) with the test [`PING_TEST`].
    pub fn ping(&self) -> PathBuf {
        let post = format!(
            "pm.test({}, () => pm.response.to.have.status(200));",
            serde_json::to_string(PING_TEST).unwrap()
        );
        let ping = request(
            "Ping",
            "GET",
            "{{baseUrl}}/ping",
            Body::None,
            scripts("", &post),
        );
        self.tool("ping.req.yaml", ping)
    }

    /// `Binary`: `GET /binary`; a body over `spill_bytes` is written to a temp file.
    pub fn binary(&self, spill_bytes: Option<u64>) -> PathBuf {
        let mut binary = request(
            "Binary",
            "GET",
            "{{baseUrl}}/binary",
            Body::None,
            Scripts::default(),
        );
        binary.settings.spill_bytes = spill_bytes;
        self.tool("binary.req.yaml", binary)
    }

    /// `Down`: a request to a port nothing listens on.
    pub fn down(&self) -> PathBuf {
        let url = format!("{}/down", closed_base());
        let down = request("Down", "GET", &url, Body::None, Scripts::default());
        self.tool("down.req.yaml", down)
    }

    /// `Slow`: a request to `base` (a [`slow_server`]) that never gets an answer.
    pub fn slow(&self, base: &str) -> PathBuf {
        let url = format!("{base}/slow");
        let slow = request("Slow", "GET", &url, Body::None, Scripts::default());
        self.tool("slow.req.yaml", slow)
    }

    /// `Get customer`: sends `X-Token: {{plain}}` and logs `token <plain>`.
    pub fn customer(&self) -> PathBuf {
        let mut customer = request(
            "Get customer",
            "GET",
            "{{baseUrl}}/customer",
            Body::None,
            scripts(
                r#"console.log("token " + pm.environment.get("plain"));"#,
                "",
            ),
        );
        customer
            .headers
            .push(sendrook_model::KeyValue::new("X-Token", "{{plain}}"));
        self.tool("get-customer.req.yaml", customer)
    }

    /// The binary as a `std` command (for a process the test signals), with the same
    /// environment as [`Fixture::sendrook`].
    pub fn command(&self) -> std::process::Command {
        let home = self.home.path();
        let mut cmd = std::process::Command::new(assert_cmd::cargo::cargo_bin("sendrook"));
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "none")
            .env("SENDROOK_DATA_DIR", self.data_dir())
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"));
        cmd
    }

    /// The binary with HOME and the XDG / AppData folders inside the fixture.
    pub fn sendrook(&self) -> Command {
        let mut cmd = Command::from_std(self.command());
        cmd.timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook send <file> --env Development --format json`.
    pub fn send_json(&self, file: &Path) -> Output {
        self.sendrook()
            .arg("send")
            .arg(file)
            .args(["--env", "Development", "--format", "json"])
            .output()
            .unwrap()
    }

    /// The data folder every run of the binary is given (`SENDROOK_DATA_DIR`).
    pub fn data_dir(&self) -> PathBuf {
        self.home.path().join("sendrook-data")
    }

    /// `sendrook send <file> --env Development`.
    pub fn send(&self, file: &Path) -> Output {
        self.sendrook()
            .arg("send")
            .arg(file)
            .args(["--env", "Development"])
            .output()
            .unwrap()
    }
}

fn copy_dir(from: &Path, to: &Path) {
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

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Stdout of `out` as exactly one JSON object followed by `\n`.
pub fn one_document(out: &Output) -> serde_json::Value {
    let text = String::from_utf8(out.stdout.clone()).expect("stdout is UTF-8");
    let json = text
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("stdout does not end with a newline: {text:?}"));
    assert!(
        !json.ends_with('\n'),
        "more than one trailing newline: {text:?}"
    );
    let doc: serde_json::Value = serde_json::from_str(json)
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}): {text:?}"));
    assert!(doc.is_object(), "{doc}");
    doc
}
