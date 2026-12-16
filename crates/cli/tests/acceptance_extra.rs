//! Extra CLI checks: `sendrook send` on a `.req.yaml` that lives INSIDE a workspace
//! created by `sendrook init` (workspace settings apply), the `--timing` breakdown
//! phases, and default settings for a standalone file (redirects followed).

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
use sendrook_model::{
    Auth, Body, Extra, Id, NodeKind, Request, RequestSettings, WorkspaceSnapshot, from_yaml,
    to_yaml,
};

const BODY: &str = "hello world";
const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 11\r\n\r\nhello world";
const FOUND: &[u8] =
    b"HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: /final\r\nContent-Length: 0\r\n\r\n";

/// Serves one connection per `(delay, response)` in order.
fn serve(script: Vec<(Duration, &'static [u8])>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for (delay, response) in script {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            read_head(&mut stream);
            thread::sleep(delay);
            let _ = stream.write_all(response);
            let _ = stream.flush();
        }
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
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_extra"),
    );
    cmd.timeout(Duration::from_secs(30));
    cmd
}

fn stdout_of(out: &std::process::Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr_of(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The file under `dir` (recursive) that parses as a `Request` with `id`.
fn find_request_file(dir: &Path, id: Id) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if let Some(found) = find_request_file(&path, id) {
                return Some(found);
            }
        } else if let Ok(text) = fs::read_to_string(&path)
            && from_yaml::<Request>(&text).is_ok_and(|r| r.id == id)
        {
            return Some(path);
        }
    }
    None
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

/// `sendrook init <tmp>/demo`, then collection "API" → folder "Auth" → `req` laid out
/// in the on-disk workspace layout (`collections/<slug>/_collection.yaml`, `<slug>/_folder.yaml`,
/// `*.req.yaml`); `ws_settings` (if any) go into `sendrook.yaml`. Returns the request
/// file located by id after the engine reopened the workspace and found `req` in it.
fn workspace_with(tmp: &Path, req: &Request, ws_settings: Option<RequestSettings>) -> PathBuf {
    sendrook()
        .current_dir(tmp)
        .args(["init", "demo"])
        .assert()
        .success();
    let root = tmp.join("demo");

    let folder = root.join("collections").join("api").join("auth");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        root.join("collections/api/_collection.yaml"),
        format!("id: {}\nname: API\n", Id::new()),
    )
    .unwrap();
    fs::write(
        folder.join("_folder.yaml"),
        format!("id: {}\nname: Auth\n", Id::new()),
    )
    .unwrap();
    fs::write(folder.join("x.req.yaml"), to_yaml(req).unwrap()).unwrap();

    if let Some(settings) = &ws_settings {
        let mut manifest = fs::read_to_string(root.join("sendrook.yaml")).unwrap();
        manifest.push_str("settings:\n");
        for line in to_yaml(settings).unwrap().lines() {
            manifest.push_str(&format!("  {line}\n"));
        }
        fs::write(root.join("sendrook.yaml"), manifest).unwrap();
    }

    let opened = open(&root);
    assert!(opened.warnings.is_empty(), "{:?}", opened.warnings);
    let auth = &opened.tree.nodes[0].children[0];
    assert_eq!((auth.kind, auth.name.as_str()), (NodeKind::Folder, "Auth"));
    assert!(matches!(&auth.children[..], [r] if r.id == req.id));

    let file = find_request_file(&root, req.id).expect("request file by id");
    assert!(file.starts_with(&root));
    file
}

#[test]
fn ac11_send_request_inside_workspace_prints_body() {
    let tmp = tempfile::tempdir().unwrap();
    let base = serve(vec![(Duration::ZERO, OK)]);
    let req = request(&format!("{base}/hello"));
    let file = workspace_with(tmp.path(), &req, None);

    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), BODY);
}

#[test]
fn ac11_send_request_inside_workspace_applies_workspace_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let base = serve(vec![(Duration::from_secs(1), OK)]);
    let req = request(&format!("{base}/slow"));
    let file = workspace_with(
        tmp.path(),
        &req,
        Some(RequestSettings {
            timeout_ms: Some(100),
            ..RequestSettings::default()
        }),
    );

    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "stdout: {}", stdout_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("error[http.timeout]"), "stderr: {stderr:?}");
}

#[test]
fn ac11_timing_breakdown_lists_every_phase_on_stderr() {
    let tmp = tempfile::tempdir().unwrap();
    let base = serve(vec![(Duration::ZERO, OK)]);
    let req = request(&format!("{base}/hello"));
    let file = workspace_with(tmp.path(), &req, None);

    let out = sendrook()
        .arg("send")
        .arg(&file)
        .arg("--timing")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), BODY, "timing must not leak into stdout");
    let stderr = stderr_of(&out);
    for phase in ["dns", "connect", "tls", "ttfb", "download", "total"] {
        assert!(
            stderr.lines().any(|l| {
                let mut w = l.split_whitespace();
                w.next() == Some(phase)
                    && w.next().is_some_and(|n| n.parse::<f64>().is_ok())
                    && w.next() == Some("ms")
            }),
            "missing `{phase} <n> ms` in stderr: {stderr:?}"
        );
    }
}

#[test]
fn ac11_standalone_file_uses_default_settings_and_follows_redirects() {
    let tmp = tempfile::tempdir().unwrap();
    let base = serve(vec![(Duration::ZERO, FOUND), (Duration::ZERO, OK)]);
    let loose = tmp.path().join("loose");
    fs::create_dir_all(&loose).unwrap();
    let file = loose.join("x.req.yaml");
    fs::write(&file, to_yaml(&request(&format!("{base}/start"))).unwrap()).unwrap();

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
}

/// A same-id copy next to a workspace request file (the workspace loads the original)
/// is sent on its own: the copy's URL is hit.
#[test]
fn send_same_id_copy_hits_the_copy_url() {
    let tmp = tempfile::tempdir().unwrap();
    let base = serve(vec![(Duration::ZERO, OK)]);
    let req = request("http://127.0.0.1:1/original");
    let original = workspace_with(tmp.path(), &req, None);
    let mut copy = req.clone();
    copy.url = format!("{base}/copy");
    let copy_path = original.with_file_name("zz-copy.req.yaml");
    fs::write(&copy_path, to_yaml(&copy).unwrap()).unwrap();

    let out = sendrook().arg("send").arg(&copy_path).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stdout_of(&out), BODY);
}

/// Body over the request's spill limit is streamed from the spill file to stdout intact.
#[test]
fn send_spilled_body_prints_it_exactly() {
    const LEN: usize = 64 * 1024;
    let mut response =
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {LEN}\r\n\r\n")
            .into_bytes();
    let body: Vec<u8> = (0..LEN).map(|i| b'a' + (i % 26) as u8).collect();
    response.extend_from_slice(&body);
    let base = serve(vec![(Duration::ZERO, response.leak())]);

    let tmp = tempfile::tempdir().unwrap();
    let mut req = request(&format!("{base}/big"));
    req.settings.spill_bytes = Some(1024);
    let file = tmp.path().join("big.req.yaml");
    fs::write(&file, to_yaml(&req).unwrap()).unwrap();

    let out = sendrook().arg("send").arg(&file).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(out.stdout, body);
}
