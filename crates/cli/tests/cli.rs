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
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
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
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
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

// ---------- request kinds ----------

/// `sendrook send` on GraphQL, WebSocket and SSE requests of an initialised
/// workspace with environment `Local`.
mod m7a {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::process::Output;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use sendrook_model::{Body, Environment, Extra, Id, RequestKind, Variable, to_yaml};
    use serde_json::{Value, json};

    use super::{request, sendrook, stderr_of, stdout_of};

    const QUERY: &str = "query Countries($continent: ID!) { continent(code: $continent) { name } }";
    const REPLY: &str = r#"{"data":{"continent":{"name":"Asia"}}}"#;

    /// `(method, target, body)` of each request the GraphQL server read.
    type Hits = Arc<Mutex<Vec<(String, String, Vec<u8>)>>>;

    /// Records `(method, target, body)` of every request and answers 200 `REPLY`.
    fn graphql_server() -> (String, Hits) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits: Hits = Arc::default();
        let rec = hits.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => head.push(byte[0]),
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let mut first = head.lines().next().unwrap_or("").split_whitespace();
                let method = first.next().unwrap_or("").to_owned();
                let target = first.next().unwrap_or("").to_owned();
                let length = (head.lines())
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = stream.read_exact(&mut body);
                rec.lock().unwrap().push((method, target, body));
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{REPLY}",
                    REPLY.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (base, hits)
    }

    /// A listener that only counts connections.
    fn counter() -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let count = Arc::new(AtomicUsize::new(0));
        let c = count.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                if stream.is_err() {
                    return;
                }
                c.fetch_add(1, Ordering::SeqCst);
            }
        });
        (host, count)
    }

    struct Proto {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        hits: Hits,
        ws: Arc<AtomicUsize>,
        sse: Arc<AtomicUsize>,
    }

    impl Proto {
        /// `sendrook send <file> --env <env> [extra]`.
        fn send(&self, file: &str, env: &str, extra: &[&str]) -> Output {
            sendrook()
                .env("SENDROOK_SECRET_STORE", "none")
                .current_dir(self.dir.parent().unwrap())
                .arg("send")
                .arg(self.dir.join(file))
                .args(["--env", env])
                .args(extra)
                .output()
                .unwrap()
        }
    }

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

    /// `sendrook init proto-api`, then collection `protocols` (`countries`, `chat`,
    /// `prices`) and environment `Local` (`api`, `continent` = `AS`).
    fn proto() -> Proto {
        let tmp = tempfile::tempdir().unwrap();
        let (base, hits) = graphql_server();
        let (ws_host, ws) = counter();
        let (sse_host, sse) = counter();
        let out = sendrook()
            .current_dir(tmp.path())
            .args(["init", "proto-api"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr_of(&out));
        let dir = tmp.path().join("proto-api");
        let coll = dir.join("collections/protocols");
        fs::create_dir_all(&coll).unwrap();
        fs::write(
            coll.join("_collection.yaml"),
            format!("id: {}\nname: Protocols\n", Id::new()),
        )
        .unwrap();
        let mut countries = request("{{api}}/graphql");
        countries.name = "Countries".into();
        countries.kind = RequestKind::Graphql;
        countries.method = "POST".into();
        countries.body = Body::Graphql {
            query: QUERY.into(),
            variables: r#"{"continent": "{{continent}}"}"#.into(),
            operation_name: Some("Countries".into()),
            extra: Extra::new(),
        };
        let mut chat = request(&format!("ws://{ws_host}/ws/chat"));
        chat.name = "Chat stream".into();
        chat.kind = RequestKind::Websocket;
        let mut prices = request(&format!("http://{sse_host}/sse/prices"));
        prices.name = "Live prices".into();
        prices.kind = RequestKind::Sse;
        for (file, r) in [("countries", countries), ("chat", chat), ("prices", prices)] {
            let path = coll.join(format!("{file}.req.yaml"));
            fs::write(path, to_yaml(&r).unwrap()).unwrap();
        }
        let envs = dir.join("environments");
        fs::create_dir_all(&envs).unwrap();
        let local = Environment {
            id: Id::new(),
            name: "Local".into(),
            color: None,
            variables: vec![var("api", &base), var("continent", "AS")],
            extra: Extra::new(),
        };
        fs::write(envs.join("local.env.yaml"), to_yaml(&local).unwrap()).unwrap();
        Proto {
            _tmp: tmp,
            dir,
            hits,
            ws,
            sse,
        }
    }

    const COUNTRIES: &str = "collections/protocols/countries.req.yaml";

    #[test]
    fn ac04_f_send_graphql_exits_zero_with_status_200() {
        let p = proto();
        let out = p.send(COUNTRIES, "Local", &["--format", "json"]);
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
        let doc: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
        assert_eq!(doc["schema"], "sendrook.send/1");
        assert_eq!(doc["response"]["status"], 200);
        let hits = p.hits.lock().unwrap().clone();
        assert_eq!(hits.len(), 1, "{hits:?}");
        let (method, target, body) = &hits[0];
        assert_eq!((method.as_str(), target.as_str()), ("POST", "/graphql"));
        let body: Value = serde_json::from_slice(body).unwrap();
        assert_eq!(
            body,
            json!({"query": QUERY, "variables": {"continent": "AS"}, "operationName": "Countries"})
        );
    }

    #[test]
    fn ac15_d_send_realtime_is_kind_unsupported_with_the_setup_exit_code() {
        let p = proto();
        let missing = p.send(COUNTRIES, "Nope", &[]);
        assert!(
            stderr_of(&missing).contains("env.not_found"),
            "{}",
            stderr_of(&missing)
        );
        let setup = missing.status.code();
        assert_ne!(setup, Some(0));

        for (file, kind) in [("chat", "websocket"), ("prices", "sse")] {
            let file = format!("collections/protocols/{file}.req.yaml");
            let out = p.send(&file, "Local", &[]);
            assert_eq!(out.status.code(), setup, "{file}: {}", stderr_of(&out));
            assert!(
                stderr_of(&out).contains("send.kind_unsupported"),
                "{}",
                stderr_of(&out)
            );
            let out = p.send(&file, "Local", &["--format", "json"]);
            assert_eq!(out.status.code(), setup, "{file}: {}", stderr_of(&out));
            let doc: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
            assert_eq!(doc["schema"], "sendrook.send/1");
            assert_eq!(doc["error"]["code"], "send.kind_unsupported");
            assert_eq!(doc["error"]["args"]["kind"], kind);
        }
        thread::sleep(Duration::from_millis(200));
        assert_eq!(p.ws.load(Ordering::SeqCst), 0);
        assert_eq!(p.sse.load(Ordering::SeqCst), 0);
        assert!(p.hits.lock().unwrap().is_empty());
    }
}
