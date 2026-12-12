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
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// `POST /echo` → `{"json": <body>, ...}` (the body echoed as is), `GET /status/404` → 404,
/// anything else `200 ok`.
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
                    _ => reply("200 OK", "ok"),
                };
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
            });
        }
    });
    base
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

    /// The binary with HOME and the XDG / AppData folders inside the fixture.
    pub fn sendrook(&self) -> Command {
        let home = self.home.path();
        let mut cmd = Command::cargo_bin("sendrook").unwrap();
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
            .env("LOCALAPPDATA", home.join("localappdata"))
            .timeout(Duration::from_secs(60));
        cmd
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
