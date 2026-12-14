//! The `shop-api` parts the CLI clauses run: made with `sendrook init` (trusted), then
//! collection `Shop` → `Get json` (rows that pass), `Missing` (`/status/404` +
//! `Status eq 200`), `Scripted` (post-script test `s` + `Status eq 200`), the empty folder
//! `Orders`, and environment `Staging`; a copy elsewhere is untrusted. The local server
//! answers `/status/<n>` and `/json` and counts requests. The binary runs with HOME, the
//! XDG / AppData folders and `SENDROOK_DATA_DIR` inside the fixture.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, Body, Environment, Extra, Id, Request,
    RequestSettings, Scripts, Variable, to_yaml,
};
use tempfile::TempDir;

pub use crate::support::stderr;

pub const GET_JSON: &str = "collections/shop/get-json.req.yaml";
pub const MISSING: &str = "collections/shop/missing.req.yaml";
pub const SCRIPTED: &str = "collections/shop/scripted.req.yaml";
pub const SCRIPTED_POST: &str = r#"pm.test("s", () => pm.expect(pm.response.code).to.equal(200));"#;
const JSON_BODY: &str = r#"{"json":{"roles":["admin","dev"],"id":7,"name":"Ann"},"items":[{"id":1},{"id":3}],"price":12.5}"#;

// ---------------------------------------------------------------- server

/// `/status/<n>` → `<n>` `{"code":<n>}`, `/json` → the fixture body with `X-Trace: abc`;
/// returns the base URL and the request paths received.
pub fn shop_server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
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
                seen.lock().unwrap().push(path.clone());
                let (status, extra, body) = match path.strip_prefix("/status/") {
                    Some(n) => (n.to_string(), String::new(), format!(r#"{{"code":{n}}}"#)),
                    None => ("200".into(), "X-Trace: abc\r\n".into(), JSON_BODY.into()),
                };
                let reply = format!(
                    "HTTP/1.1 {status} S\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    (base, paths)
}

// ---------------------------------------------------------------- model

pub fn row(target: AssertTarget, op: AssertOp, expected: &str) -> Assertion {
    Assertion {
        target,
        op,
        expected: expected.into(),
        enabled: true,
        extra: Extra::new(),
    }
}

fn status_eq_200() -> Assertion {
    row(AssertTarget::Status, AssertOp::Eq, "200")
}

fn request(name: &str, url: &str, assertions: Vec<Assertion>, post: &str) -> Request {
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
        assertions,
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn write_shop(root: &Path, base: &str) {
    let manifest = root.join("sendrook.yaml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("order:\n- shop\n");
    fs::write(&manifest, text).unwrap();
    write(
        root,
        "collections/shop/_collection.yaml",
        &format!(
            "id: {}\nname: Shop\norder:\n- get-json\n- missing\n- scripted\n- orders\n",
            Id::new()
        ),
    );
    write(
        root,
        "collections/shop/orders/_folder.yaml",
        &format!("id: {}\nname: Orders\n", Id::new()),
    );
    let trace = row(
        AssertTarget::Header {
            name: "X-Trace".into(),
        },
        AssertOp::Eq,
        "abc",
    );
    let requests = [
        (
            GET_JSON,
            request(
                "Get json",
                "{{baseUrl}}/json",
                vec![status_eq_200(), trace],
                "",
            ),
        ),
        (
            MISSING,
            request(
                "Missing",
                "{{baseUrl}}/status/404",
                vec![status_eq_200()],
                "",
            ),
        ),
        (
            SCRIPTED,
            request(
                "Scripted",
                "{{baseUrl}}/json",
                vec![status_eq_200()],
                SCRIPTED_POST,
            ),
        ),
    ];
    for (rel, r) in requests {
        write(root, rel, &to_yaml(&r).unwrap());
    }
    let staging = Environment {
        id: Id::new(),
        name: "Staging".into(),
        color: None,
        variables: vec![Variable {
            key: "baseUrl".into(),
            value: base.into(),
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Extra::new(),
        }],
        extra: Extra::new(),
    };
    write(
        root,
        "environments/staging.env.yaml",
        &to_yaml(&staging).unwrap(),
    );
}

// ---------------------------------------------------------------- fixture

pub struct Fx {
    pub tmp: TempDir,
    pub home: TempDir,
    pub root: PathBuf,
    pub paths: Arc<Mutex<Vec<String>>>,
}

impl Fx {
    pub fn new() -> Fx {
        let (base, paths) = shop_server();
        let tmp = tempfile::tempdir().unwrap();
        let fx = Fx {
            root: tmp.path().join("shop-api"),
            tmp,
            home: tempfile::tempdir().unwrap(),
            paths,
        };
        let out = fx
            .sendrook(fx.tmp.path())
            .args(["init", "shop-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        write_shop(&fx.root, &base);
        fx
    }

    pub fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }

    /// The binary with HOME, XDG / AppData and the data dir in the fixture, run in `cwd`.
    pub fn sendrook(&self, cwd: &Path) -> Command {
        let home = self.home.path();
        let mut cmd = Command::from_std(std::process::Command::new(env!("CARGO_BIN_EXE_sendrook")));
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
            .current_dir(cwd)
            .timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook <verb> <args…> --env Staging`, run in the temp folder.
    pub fn cli(&self, verb: &str, args: &[&str]) -> Output {
        self.sendrook(self.tmp.path())
            .arg(verb)
            .args(args)
            .args(["--env", "Staging"])
            .output()
            .unwrap()
    }

    /// A copy of the workspace in another folder (not trusted).
    pub fn untrusted_copy(&self) -> PathBuf {
        let to = self.tmp.path().join("clone");
        copy_dir(&self.root, &to);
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

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Stdout and stderr together.
pub fn output(out: &Output) -> String {
    format!("{}\n{}", stdout(out), stderr(out))
}

pub fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l.trim_end() == line)
}

/// Stdout parsed as one JSON document.
pub fn json_out(out: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(out))
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{}", stdout(out)))
}

/// Every test of every item of a `sendrook.run/1` document.
pub fn run_tests(doc: &serde_json::Value) -> Vec<serde_json::Value> {
    doc["iterations"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|i| i["items"].as_array().cloned().unwrap_or_default())
        .flat_map(|it| it["tests"].as_array().cloned().unwrap_or_default())
        .collect()
}
