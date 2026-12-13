//! `sendrook init` / `sendrook send` end to end against local servers
//! (127.0.0.1:0, std threads).

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use std::thread;
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::Engine;
use sendrook_model::{Auth, Body, Extra, Id, Request, RequestSettings, WorkspaceSnapshot, to_yaml};

const BODY: &str = "hello world";
const OK: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 11\r\n\r\nhello world";
const ERR: &[u8] = b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\n\r\nboom";

// ---------- helpers ----------

/// Answers one connection with `response`; returns the base URL.
fn serve_once(response: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        read_head(&mut stream);
        let _ = stream.write_all(response);
        let _ = stream.flush();
    });
    base
}

fn read_head(stream: &mut TcpStream) {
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
}

/// A port nothing listens on (bound, then released).
fn closed_port_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}/x")
}

fn request(url: &str) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        id: Id::new(),
        name: "x".into(),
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
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-cli"),
    );
    cmd.timeout(Duration::from_secs(30));
    cmd
}

fn standalone_request(tmp: &Path, url: &str) -> PathBuf {
    let dir = tmp.join("loose");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("x.req.yaml");
    fs::write(&file, to_yaml(&request(url)).unwrap()).unwrap();
    file
}

fn stdout_of(out: &std::process::Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr_of(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Opens `root` with a fresh engine, polling on this thread; the engine does the
/// work on its own runtime and wakes us when done.
fn open(root: &Path) -> WorkspaceSnapshot {
    struct Unpark(thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let engine = Engine::new().unwrap();
    let waker = Arc::new(Unpark(thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut opening = pin!(engine.open_workspace(root));
    loop {
        if let Poll::Ready(r) = opening.as_mut().poll(&mut cx) {
            return r.unwrap();
        }
        thread::park();
    }
}

// ---------- init ----------

#[test]
fn init_creates_a_workspace_that_reopens() {
    let tmp = tempfile::tempdir().unwrap();
    sendrook()
        .current_dir(tmp.path())
        .args(["init", "demo"])
        .assert()
        .success();
    let root = tmp.path().join("demo");
    assert!(root.join("sendrook.yaml").is_file());
    let opened = open(&root);
    assert!(opened.warnings.is_empty());
}

#[test]
fn init_with_name_sets_the_workspace_name() {
    let tmp = tempfile::tempdir().unwrap();
    sendrook()
        .current_dir(tmp.path())
        .args(["init", "demo", "--name", "My API"])
        .assert()
        .success();
    let opened = open(&tmp.path().join("demo"));
    assert_eq!(opened.tree.name, "My API");
}

// ---------- send ----------

#[test]
fn send_standalone_request_file_prints_body_exactly() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &format!("{}/hello", serve_once(OK)));
    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), BODY);
}

#[test]
fn send_include_prints_status_line_and_headers_before_body() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &format!("{}/hello", serve_once(OK)));
    let out = sendrook()
        .arg("send")
        .arg(&file)
        .arg("-i")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    let stdout = stdout_of(&out);
    assert!(stdout.starts_with("HTTP/1.1 200 OK"), "stdout: {stdout:?}");
    assert!(stdout.ends_with(BODY), "stdout: {stdout:?}");
    let head = &stdout[..stdout.len() - BODY.len()];
    let has_header = |name: &str, value: &str| {
        head.lines().skip(1).any(|line| {
            line.trim_end_matches('\r')
                .split_once(':')
                .is_some_and(|(k, v)| k.eq_ignore_ascii_case(name) && v.trim() == value)
        })
    };
    assert!(
        has_header("content-type", "text/plain"),
        "stdout: {stdout:?}"
    );
    assert!(has_header("content-length", "11"), "stdout: {stdout:?}");
}

#[test]
fn send_include_long_flag() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &format!("{}/hello", serve_once(OK)));
    let out = sendrook()
        .arg("send")
        .arg(&file)
        .arg("--include")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert!(stdout_of(&out).starts_with("HTTP/1.1 200 OK"));
}

#[test]
fn send_timing_prints_breakdown_to_stderr() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &format!("{}/hello", serve_once(OK)));
    let out = sendrook()
        .arg("send")
        .arg(&file)
        .arg("--timing")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), BODY);
    let stderr = stderr_of(&out);
    assert!(
        stderr.chars().any(|c| c.is_ascii_digit()),
        "stderr: {stderr:?}"
    );
}

#[test]
fn send_http_500_still_exits_zero() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &format!("{}/fail", serve_once(ERR)));
    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), "boom");
}

#[test]
fn send_to_closed_port_exits_one_with_connect_code() {
    let tmp = tempfile::tempdir().unwrap();
    let file = standalone_request(tmp.path(), &closed_port_url());
    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("error[http.connect]"), "stderr: {stderr:?}");
}

#[test]
fn send_missing_file_exits_one_naming_the_path() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("nope.req.yaml");
    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("error["), "stderr: {stderr:?}");
    assert!(
        stderr.contains(&file.display().to_string()),
        "stderr: {stderr:?}"
    );
}
