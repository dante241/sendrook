//! The "Fixture chung" of the CLI clauses: the local server that records every request
//! before it answers (`/ok`, `/status/<n>`, `/slow` after 1.2 s, `/login` setting
//! `sid=<k>`, `/me` echoing its `Cookie`, `/echo` answering its headers as JSON), and the
//! `load-api` workspace made by `sendrook init` (trusted) and filled in the on-disk layout:
//! collection `Load` (`Ok`, `Slow`, `Echo`, `Key`, `Err500`, `Assert404`, `Scripted`,
//! `Prompted`, `Strict`, folder `Session` → `Me`, `Login`), environments `Local` (secret
//! `token` = `s3cret` in the age file, prompt `order_id`) and `Remote`. The binary runs
//! with HOME, the XDG / AppData folders and `SENDROOK_DATA_DIR` inside the fixture, the
//! file secret store unlocked by a passphrase and a temp cwd. The server also answers
//! `GET /health` 200 for the copy of `action/selftest`.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use assert_cmd::Command;
use sendrook_engine::{AgeFileStore, SecretStore, secret_key};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, BearerAuth, Body, Environment, Extra, Id, KeyValue,
    Request, RequestSettings, Scripts, SecretScope, Variable, to_yaml,
};
use tempfile::TempDir;

pub use crate::support::stderr;

pub const PASSPHRASE: &str = "pw";
pub const REMOTE_BASE: &str = "http://sendrook-remote.invalid";
pub const SCRIPTED_PRE: &str = "pm.request.headers.add({key: 'X-Script', value: '1'})";

pub const LOAD: &str = "collections/load";
pub const OK: &str = "collections/load/ok.req.yaml";
pub const SLOW: &str = "collections/load/slow.req.yaml";
pub const ECHO: &str = "collections/load/echo.req.yaml";
pub const KEY: &str = "collections/load/key.req.yaml";
pub const ERR500: &str = "collections/load/err500.req.yaml";
pub const ASSERT404: &str = "collections/load/assert404.req.yaml";
pub const SCRIPTED: &str = "collections/load/scripted.req.yaml";
pub const PROMPTED: &str = "collections/load/prompted.req.yaml";
pub const STRICT: &str = "collections/load/strict.req.yaml";
pub const ME: &str = "collections/load/session/me.req.yaml";
pub const LOGIN: &str = "collections/load/session/login.req.yaml";

// ---------------------------------------------------------------- server

/// One request as the server read it, with its arrival time.
#[derive(Clone, Debug)]
pub struct Hit {
    pub at: Instant,
    pub method: String,
    pub target: String,
    /// Names lower-cased.
    pub headers: Vec<(String, String)>,
}

impl Hit {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone)]
pub struct Server {
    pub base: String,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    pub fn count_path(&self, path: &str) -> usize {
        self.hits().iter().filter(|h| h.path() == path).count()
    }

    pub fn paths(&self) -> Vec<String> {
        self.hits().iter().map(|h| h.path().to_string()).collect()
    }

    /// Waits until the server received `n` requests on `path`.
    pub fn wait_for(&self, path: &str, n: usize) {
        let start = Instant::now();
        while self.count_path(path) < n {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "no {n} requests on {path}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn read_hit(stream: &mut TcpStream) -> Option<Hit> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let headers = lines
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    Some(Hit {
        at: Instant::now(),
        method,
        target,
        headers,
    })
}

fn reply(status: u16, extra: &[(&str, String)], body: &str) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} Status\r\n");
    for (k, v) in extra {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    out.into_bytes()
}

fn route(hit: &Hit, logins: &AtomicUsize) -> Vec<u8> {
    let json = [("Content-Type", "application/json".to_string())];
    let path = hit.path();
    if let Some(n) = path.strip_prefix("/status/") {
        let n: u16 = n.parse().unwrap_or(500);
        return reply(n, &json, &format!(r#"{{"code":{n}}}"#));
    }
    match path {
        "/ok" => reply(200, &json, r#"{"ok":true}"#),
        // What the `ci.yml` job serves to `action/selftest` (AC-27.d).
        "/health" => reply(200, &[], "ok"),
        "/slow" => {
            thread::sleep(Duration::from_millis(1200));
            reply(200, &json, r#"{"ok":true}"#)
        }
        "/login" => {
            let k = logins.fetch_add(1, Ordering::SeqCst) + 1;
            reply(200, &[("Set-Cookie", format!("sid={k}; Path=/"))], "{}")
        }
        "/me" => reply(200, &[], hit.header("cookie").unwrap_or_default()),
        "/echo" => {
            let headers: serde_json::Map<String, serde_json::Value> = hit
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().into()))
                .collect();
            reply(200, &json, &serde_json::Value::Object(headers).to_string())
        }
        _ => reply(404, &[], ""),
    }
}

/// The fixture server on `127.0.0.1:<port>`.
pub fn load_server() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(Mutex::new(Vec::new()));
    let rec = hits.clone();
    let logins = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (rec, logins) = (rec.clone(), logins.clone());
            thread::spawn(move || {
                let Some(hit) = read_hit(&mut stream) else {
                    return;
                };
                rec.lock().unwrap().push(hit.clone());
                let _ = stream.write_all(&route(&hit, &logins));
                let _ = stream.flush();
            });
        }
    });
    Server { base, hits }
}

// ---------------------------------------------------------------- workspace files

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

pub fn request(name: &str, url: &str) -> Request {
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
        assertions: vec![],
    }
}

pub fn status_eq_200() -> Assertion {
    Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    }
}

pub fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn node(name: &str, order: &[&str]) -> String {
    let mut out = format!("id: {}\nname: {name}\norder:\n", Id::new());
    for o in order {
        out.push_str(&format!("- {o}\n"));
    }
    out
}

fn environment(name: &str, variables: Vec<Variable>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        color: None,
        variables,
        extra: Extra::new(),
    }
}

/// Writes collection `Load`, `Local` (server at `base`) and `Remote` under `root`; returns
/// the id of `Local`.
fn write_load_api(root: &Path, base: &str) -> Id {
    let manifest = root.join("sendrook.yaml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("order:\n- load\n");
    fs::write(&manifest, text).unwrap();

    let at = |p: &str| format!("{{{{baseUrl}}}}{p}");
    let mut echo = request("Echo", &at("/echo"));
    echo.headers = vec![KeyValue::new("X-Env", "{{envVal}}")];
    echo.auth = Auth::Bearer(BearerAuth {
        token: "{{token}}".into(),
        prefix: None,
        extra: Extra::new(),
    });
    let mut assert404 = request("Assert404", &at("/status/404"));
    assert404.assertions = vec![status_eq_200()];
    let mut scripted = request("Scripted", &at("/echo"));
    scripted.scripts.pre_request = SCRIPTED_PRE.into();
    let items = [
        ("ok", request("Ok", &at("/ok"))),
        ("slow", request("Slow", &at("/slow"))),
        ("echo", echo),
        ("key", request("Key", &at("/ok?api_key=abc123"))),
        ("err500", request("Err500", &at("/status/500"))),
        ("assert404", assert404),
        ("scripted", scripted),
        ("prompted", request("Prompted", &at("/ok?o={{order_id}}"))),
        ("strict", request("Strict", &at("/ok?x={{nope}}"))),
    ];
    let mut order: Vec<&str> = items.iter().map(|(f, _)| *f).collect();
    order.push("session");
    write(
        root,
        "collections/load/_collection.yaml",
        &node("Load", &order),
    );
    for (file, r) in &items {
        write(
            root,
            &format!("{LOAD}/{file}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    write(
        root,
        "collections/load/session/_folder.yaml",
        &node("Session", &["me", "login"]),
    );
    write(root, ME, &to_yaml(&request("Me", &at("/me"))).unwrap());
    write(
        root,
        LOGIN,
        &to_yaml(&request("Login", &at("/login"))).unwrap(),
    );

    let mut token = var("token", "");
    token.secret = true;
    let mut order_id = var("order_id", "");
    order_id.prompt = true;
    let local = environment(
        "Local",
        vec![var("baseUrl", base), var("envVal", "e1"), token, order_id],
    );
    let remote = environment("Remote", vec![var("baseUrl", REMOTE_BASE)]);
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

pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

// ---------------------------------------------------------------- fixture

pub struct LoadFx {
    pub tmp: TempDir,
    pub home: TempDir,
    /// Working directory of every command (`sendrook-reports/` lands here).
    pub cwd: TempDir,
    pub root: PathBuf,
    pub server: Server,
}

impl LoadFx {
    /// `sendrook init load-api`, then the files of the fixture and the secret `token`.
    pub fn new() -> LoadFx {
        let tmp = tempfile::tempdir().unwrap();
        let fx = LoadFx {
            server: load_server(),
            root: tmp.path().join("load-api"),
            tmp,
            home: tempfile::tempdir().unwrap(),
            cwd: tempfile::tempdir().unwrap(),
        };
        let out = fx
            .sendrook()
            .current_dir(fx.tmp.path())
            .args(["init", "load-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        let local = write_load_api(&fx.root, &fx.server.base);
        let path = fx.root.join(".sendrook").join("secrets.age");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let store = AgeFileStore::open(&path, PASSPHRASE).unwrap();
        let key = secret_key(
            &fx.workspace_id(),
            &SecretScope::Environment { id: local },
            "token",
        );
        store.set(&key, "s3cret").unwrap();
        fx
    }

    /// Workspace id from `sendrook.yaml`.
    pub fn workspace_id(&self) -> Id {
        let text = fs::read_to_string(self.root.join("sendrook.yaml")).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix("id:"))
            .map(|v| v.trim().trim_matches('"').parse().unwrap())
            .expect("sendrook.yaml has an id")
    }

    pub fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }

    /// A copy of the workspace in another folder (not trusted).
    pub fn untrusted_copy(&self) -> PathBuf {
        let to = self.tmp.path().join("clone");
        copy_tree(&self.root, &to);
        to
    }

    /// The binary with HOME, XDG / AppData, the data dir and the file secret store in the
    /// fixture, running in `cwd`.
    pub fn std_command(&self) -> StdCommand {
        self.command(PASSPHRASE)
    }

    /// [`LoadFx::std_command`] with the file secret store unlocked by `passphrase`.
    pub fn command(&self, passphrase: &str) -> StdCommand {
        let home = self.home.path();
        let mut cmd = StdCommand::new(env!("CARGO_BIN_EXE_sendrook"));
        cmd.env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env_remove("LANG")
            .env_remove("LANGUAGE")
            .env("SENDROOK_SECRET_STORE", "file")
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

    pub fn sendrook(&self) -> Command {
        let mut cmd = Command::from_std(self.std_command());
        cmd.timeout(Duration::from_secs(60));
        cmd
    }

    /// `sendrook <args…>`.
    pub fn cli(&self, args: &[&str]) -> Output {
        self.sendrook().args(args).output().unwrap()
    }

    /// `sendrook load <workspace>/<rel> --env Local <args…>`.
    pub fn load(&self, rel: &str, args: &[&str]) -> Output {
        let target = self.path(rel);
        let mut all = vec!["load", target.as_str(), "--env", "Local"];
        all.extend(args);
        self.cli(&all)
    }

    /// Runs `sendrook <args…>`, sends SIGINT once the server received `n` requests on
    /// `path` and returns the output with the time from the signal to the exit.
    #[cfg(unix)]
    pub fn interrupted(&self, args: &[&str], path: &str, n: usize) -> (Output, Duration) {
        let child = self
            .std_command()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        self.server.wait_for(path, n);
        let at = Instant::now();
        let kill = StdCommand::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        let out = child.wait_with_output().unwrap();
        (out, at.elapsed())
    }
}

// ---------------------------------------------------------------- output

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Both streams, for assertion messages.
pub fn output(out: &Output) -> String {
    format!("stdout:\n{}\nstderr:\n{}", stdout(out), stderr(out))
}

#[track_caller]
pub fn exits(out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{}", output(out));
}

/// Stdout parsed as one JSON document.
pub fn json_out(out: &Output) -> serde_json::Value {
    serde_json::from_str(&stdout(out))
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}):\n{}", stdout(out)))
}

/// Whether stderr has a line starting `error[<code>]`.
pub fn has_error(out: &Output, code: &str) -> bool {
    let start = format!("error[{code}]");
    stderr(out).lines().any(|l| l.starts_with(&start))
}

/// Value of message `id` of `locales/<lang>/<file>` (first line).
pub fn ftl_value(lang: &str, file: &str, id: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    let text = fs::read_to_string(&path).unwrap();
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#']))
        .find_map(|l| {
            l.split_once('=')
                .filter(|(k, _)| k.trim() == id)
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_else(|| panic!("{lang}/{file} lacks {id}"))
}

/// Ids of the messages of `locales/<lang>/<file>` starting with `prefix`.
pub fn ftl_ids(lang: &str, file: &str, prefix: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    let text = fs::read_to_string(&path).unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#']))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_string()))
        .filter(|k| k.starts_with(prefix))
        .collect()
}

/// Files of `dir` (names), sorted; empty when it does not exist.
pub fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|it| {
            it.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Whether `name` is `<stem>-<YYYYMMDD-HHMMSS>.<ext>`.
pub fn stamped(name: &str, stem: &str, ext: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(stem)
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_suffix(&format!(".{ext}")))
    else {
        return false;
    };
    let b = rest.as_bytes();
    b.len() == 15
        && b[8] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || c.is_ascii_digit())
}
