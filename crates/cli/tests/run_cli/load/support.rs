//! The `load-api` fixture of `sendrook load`: a local server that records every request
//! (`/ok`, `/status/<n>`, `/slow` after 1.2 s, `/login` setting `sid=<k>`, `/me` echoing
//! its `Cookie`, `/echo` answering its headers as JSON), and the workspace made by
//! `sendrook init` (trusted) and filled in the on-disk layout: collection `Load` (`Ok`,
//! `Slow`, `Echo`, `Key`, `Err500`, `Assert404`, `Scripted`, `Prompted`, `Strict`, folder
//! `Session` → `Me`, `Login`), env `Local` (`envVal = e1`, secret `token = s3cret` in the
//! age file, prompt `order_id`) and env `Remote`. The binary runs with HOME, XDG and the
//! data dir in the fixture, the file secret store unlocked by a passphrase, a temp cwd.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::{AgeFileStore, SecretStore, secret_key};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, BearerAuth, Body, Environment, Extra, Id, KeyValue,
    Request, RequestSettings, Scripts, SecretScope, Variable, to_yaml,
};
use tempfile::TempDir;

use crate::support::{stderr, stdout};

pub const PASSPHRASE: &str = "pw";
pub const LOAD: &str = "collections/load";
pub const OK: &str = "collections/load/ok.req.yaml";
pub const SLOW: &str = "collections/load/slow.req.yaml";
pub const ECHO: &str = "collections/load/echo.req.yaml";
pub const ERR500: &str = "collections/load/err500.req.yaml";
pub const ASSERT404: &str = "collections/load/assert404.req.yaml";
pub const SCRIPTED: &str = "collections/load/scripted.req.yaml";
pub const PROMPTED: &str = "collections/load/prompted.req.yaml";

/// Paths (without query) and lower-cased headers of the requests the server received.
type Hits = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;

fn route(path: &str, headers: &[(String, String)], logins: &AtomicUsize) -> (u16, String, String) {
    let header = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    if let Some(n) = path.strip_prefix("/status/") {
        return (
            n.parse().unwrap_or(500),
            String::new(),
            format!(r#"{{"code":{n}}}"#),
        );
    }
    match path {
        "/ok" => (200, String::new(), r#"{"ok":true}"#.into()),
        "/slow" => {
            thread::sleep(Duration::from_millis(1200));
            (200, String::new(), r#"{"ok":true}"#.into())
        }
        "/login" => {
            let k = logins.fetch_add(1, Ordering::SeqCst) + 1;
            (200, format!("Set-Cookie: sid={k}; Path=/\r\n"), "{}".into())
        }
        "/me" => (200, String::new(), header("cookie").unwrap_or_default()),
        "/echo" => {
            let map: serde_json::Map<_, _> = (headers.iter())
                .map(|(k, v)| (k.clone(), serde_json::Value::from(v.as_str())))
                .collect();
            (
                200,
                String::new(),
                serde_json::Value::Object(map).to_string(),
            )
        }
        _ => (404, String::new(), String::new()),
    }
}

fn serve() -> (String, Hits) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits: Hits = Arc::default();
    let (rec, logins) = (hits.clone(), Arc::new(AtomicUsize::new(0)));
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (rec, logins) = (rec.clone(), logins.clone());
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
                let mut lines = head.split("\r\n");
                let target = lines.next().unwrap_or("").split(' ').nth(1).unwrap_or("");
                let path = target.split('?').next().unwrap_or("").to_string();
                let headers: Vec<(String, String)> = (lines.filter_map(|l| l.split_once(':')))
                    .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
                    .collect();
                rec.lock().unwrap().push((path.clone(), headers.clone()));
                let (status, extra, body) = route(&path, &headers, &logins);
                let reply = format!(
                    "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            });
        }
    });
    (base, hits)
}

fn var(key: &str, value: &str, secret: bool, prompt: bool) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

fn request(name: &str, method: &str, url: &str) -> Request {
    Request {
        id: Id::new(),
        name: name.into(),
        method: method.into(),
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
        assertions: vec![],
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn node(name: &str, order: &[&str]) -> String {
    let items: String = order.iter().map(|o| format!("- {o}\n")).collect();
    format!("id: {}\nname: {name}\norder:\n{items}", Id::new())
}

/// Writes collection `Load` and the environments under `root`; returns the id of `Local`.
fn write_load_api(root: &Path, base: &str) -> Id {
    let manifest = root.join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap() + "order:\n- load\n";
    fs::write(&manifest, text).unwrap();
    let at = |p: &str| format!("{{{{baseUrl}}}}{p}");
    let mut echo = request("Echo", "GET", &at("/echo"));
    echo.headers = vec![KeyValue::new("X-Env", "{{envVal}}")];
    echo.auth = Auth::Bearer(BearerAuth {
        token: "{{token}}".into(),
        prefix: None,
        extra: Extra::new(),
    });
    let mut assert404 = request("Assert404", "GET", &at("/status/404"));
    assert404.assertions = vec![Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }];
    let mut scripted = request("Scripted", "GET", &at("/echo"));
    scripted.scripts.pre_request = "pm.request.headers.add({key: 'X-Script', value: '1'})".into();
    let items = [
        ("ok", request("Ok", "GET", &at("/ok"))),
        ("slow", request("Slow", "GET", &at("/slow"))),
        ("echo", echo),
        ("key", request("Key", "GET", &at("/ok?api_key=abc123"))),
        ("err500", request("Err500", "GET", &at("/status/500"))),
        ("assert404", assert404),
        ("scripted", scripted),
        (
            "prompted",
            request("Prompted", "GET", &at("/ok?o={{order_id}}")),
        ),
        ("strict", request("Strict", "GET", &at("/ok?x={{nope}}"))),
        ("session/me", request("Me", "GET", &at("/me"))),
        ("session/login", request("Login", "GET", &at("/login"))),
    ];
    let mut order: Vec<&str> = items[..9].iter().map(|(f, _)| *f).collect();
    order.push("session");
    write(
        root,
        &format!("{LOAD}/_collection.yaml"),
        &node("Load", &order),
    );
    write(
        root,
        &format!("{LOAD}/session/_folder.yaml"),
        &node("Session", &["me", "login"]),
    );
    for (file, r) in &items {
        write(
            root,
            &format!("{LOAD}/{file}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    let env = |name: &str, variables| Environment {
        id: Id::new(),
        name: name.into(),
        color: None,
        variables,
        extra: Extra::new(),
    };
    let local = env(
        "Local",
        vec![
            var("baseUrl", base, false, false),
            var("envVal", "e1", false, false),
            var("token", "", true, false),
            var("order_id", "", false, true),
        ],
    );
    let remote = env(
        "Remote",
        vec![var(
            "baseUrl",
            "http://sendrook-remote.invalid",
            false,
            false,
        )],
    );
    write(
        root,
        "environments/local.env.yaml",
        &to_yaml(&local).unwrap(),
    );
    write(
        root,
        "environments/remote.env.yaml",
        &to_yaml(&remote).unwrap(),
    );
    local.id
}

pub struct LoadApi {
    pub tmp: TempDir,
    pub home: TempDir,
    /// Working directory of every command (`sendrook-reports/` lands here).
    pub cwd: TempDir,
    pub root: PathBuf,
    hits: Hits,
}

impl LoadApi {
    /// `sendrook init load-api`, the files of the fixture and the secret `token`.
    pub fn new() -> LoadApi {
        let (base, hits) = serve();
        let tmp = tempfile::tempdir().unwrap();
        let (home, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let fx = LoadApi {
            root: tmp.path().join("load-api"),
            tmp,
            home,
            cwd,
            hits,
        };
        let mut init = fx.command(PASSPHRASE);
        let out = init
            .current_dir(fx.tmp.path())
            .args(["init", "load-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        let local = write_load_api(&fx.root, &base);
        let manifest = fs::read_to_string(fx.root.join("sendrook.yaml")).unwrap();
        let ws: Id = (manifest.lines().find_map(|l| l.strip_prefix("id:")))
            .map(|v| v.trim().trim_matches('"').parse().unwrap())
            .expect("sendrook.yaml has an id");
        fs::create_dir_all(fx.root.join(".sendrook")).unwrap();
        let store = AgeFileStore::open(&fx.root.join(".sendrook/secrets.age"), PASSPHRASE).unwrap();
        let key = secret_key(&ws, &SecretScope::Environment { id: local }, "token");
        store.set(&key, "s3cret").unwrap();
        fx
    }

    /// The binary with the fixture's HOME, XDG, data dir and file store (`passphrase`).
    pub fn command(&self, passphrase: &str) -> StdCommand {
        let home = self.home.path();
        let mut cmd = StdCommand::new(env!("CARGO_BIN_EXE_sendrook"));
        for v in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
            cmd.env_remove(v);
        }
        cmd.env("SENDROOK_SECRET_STORE", "file")
            .env("SENDROOK_SECRETS_PASSPHRASE", passphrase)
            .env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("APPDATA", home.join("appdata"))
            .env("LOCALAPPDATA", home.join("localappdata"))
            .env("SENDROOK_DATA_DIR", home.join("sendrook-data"))
            .current_dir(self.cwd.path());
        cmd
    }

    pub fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }

    /// `sendrook load <workspace>/<rel> <args…>`.
    pub fn load_raw(&self, rel: &str, args: &[&str]) -> Output {
        let mut cmd = self.command(PASSPHRASE);
        cmd.arg("load")
            .arg(self.path(rel))
            .args(args)
            .output()
            .unwrap()
    }

    /// `sendrook load <workspace>/<rel> --env Local <args…>`.
    pub fn load(&self, rel: &str, args: &[&str]) -> Output {
        self.load_raw(rel, &[&["--env", "Local"], args].concat())
    }

    /// Stdout and stderr of `sendrook load <workspace>/<rel> <args…>` interleaved in one
    /// text as written, with the exit code.
    pub fn load_interleaved(&self, rel: &str, args: &[&str]) -> (Option<i32>, String) {
        let file = self.tmp.path().join("interleaved.txt");
        let sink = File::create(&file).unwrap();
        let mut cmd = self.command(PASSPHRASE);
        cmd.arg("load").arg(self.path(rel)).args(args);
        let status = (cmd.stdout(sink.try_clone().unwrap()).stderr(sink))
            .status()
            .unwrap();
        (status.code(), fs::read_to_string(file).unwrap())
    }

    /// Runs `sendrook load <workspace>/<rel> --env Local <args…>`, sends SIGINT once the
    /// server received `/slow` and returns the output with the time from the signal.
    #[cfg(unix)]
    pub fn interrupted(&self, rel: &str, args: &[&str]) -> (Output, Duration) {
        let mut cmd = self.command(PASSPHRASE);
        cmd.args(["load", &self.path(rel), "--env", "Local"])
            .args(args);
        let child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while self.paths().iter().all(|p| p != "/slow") {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "no request on /slow"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let at = Instant::now();
        let kill = StdCommand::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status();
        assert!(kill.unwrap().success());
        (child.wait_with_output().unwrap(), at.elapsed())
    }

    /// Paths of the requests the server received, in arrival order.
    pub fn paths(&self) -> Vec<String> {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// Values of header `name` (lower-case) of the requests on `path`.
    pub fn header_values(&self, path: &str, name: &str) -> Vec<String> {
        let hits = self.hits.lock().unwrap();
        (hits.iter().filter(|(p, _)| p == path))
            .filter_map(|(_, h)| h.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
            .collect()
    }
}

/// Both streams, for assertion messages.
pub fn output(out: &Output) -> String {
    format!("stdout:\n{}\nstderr:\n{}", stdout(out), stderr(out))
}

#[track_caller]
pub fn exits(out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{}", output(out));
}

/// Whether stderr has a line starting `error[<code>]`.
pub fn has_error(out: &Output, code: &str) -> bool {
    let start = format!("error[{code}]");
    stderr(out).lines().any(|l| l.starts_with(&start))
}

/// Index of the first line of `text` starting with `prefix`.
pub fn line_index(text: &str, prefix: &str) -> Option<usize> {
    text.lines().position(|l| l.starts_with(prefix))
}
