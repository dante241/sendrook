//! `Engine` opens workspaces / standalone request files, merges settings
//! (request → folder → collection → workspace → defaults), resolves relative
//! paths against the root and owns its runtime.
//! Local servers only (127.0.0.1:0), std threads so plain `#[test]` works too.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Folder, Id, Item, KeyValue, Request,
    RequestSettings, Response, ResponseBody, SentRequest, Workspace, WorkspaceSnapshot, from_yaml,
    to_yaml,
};

const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok";
const FOUND: &[u8] =
    b"HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: /final\r\nContent-Length: 0\r\n\r\n";

// ---------- local servers ----------

/// Serves one connection per `(delay, response)` entry in order: reads one request,
/// forwards its exact bytes, waits `delay`, writes `response`, closes.
fn serve(script: Vec<(Duration, &'static [u8])>) -> (String, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for (delay, response) in script {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let raw = read_request(&mut stream);
            let _ = tx.send(raw);
            thread::sleep(delay);
            let _ = stream.write_all(response);
            let _ = stream.flush();
        }
    });
    (base, rx)
}

/// Redirect chain, forever: `/hop/N` → 302 to `/hop/N-1`; `/hop/0` → 200.
fn serve_hops() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let raw = read_request(&mut stream);
            let head = String::from_utf8_lossy(&raw);
            let n: u32 = head
                .split(' ')
                .nth(1)
                .and_then(|p| p.strip_prefix("/hop/"))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            let response = if n == 0 {
                OK.to_vec()
            } else {
                format!(
                    "HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: /hop/{}\r\nContent-Length: 0\r\n\r\n",
                    n - 1
                )
                .into_bytes()
            };
            let _ = stream.write_all(&response);
            let _ = stream.flush();
        }
    });
    base
}

/// Head up to CRLFCRLF plus a `Content-Length` body; exact bytes received.
fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return buf,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let len = String::from_utf8_lossy(&buf[..head_end])
        .split("\r\n")
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| v.trim().parse::<usize>().unwrap())
        .unwrap_or(0);
    while buf.len() < head_end + len {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    buf
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn body_of(raw: &[u8]) -> &[u8] {
    &raw[find(raw, b"\r\n\r\n").unwrap() + 4..]
}

fn recv(rx: &mpsc::Receiver<Vec<u8>>) -> Vec<u8> {
    rx.recv_timeout(Duration::from_secs(10)).unwrap()
}

// ---------- model builders ----------

fn timeout(ms: u64) -> RequestSettings {
    RequestSettings {
        timeout_ms: Some(ms),
        ..RequestSettings::default()
    }
}

fn no_redirects() -> RequestSettings {
    RequestSettings {
        follow_redirects: Some(false),
        ..RequestSettings::default()
    }
}

fn request(method: &str, url: &str) -> Request {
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
        name: "req".into(),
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
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn folder(settings: RequestSettings, items: Vec<Item>) -> Folder {
    Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "folder".into(),
        auth: Auth::Inherit,
        settings,
        items,
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

fn collection(settings: RequestSettings, items: Vec<Item>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "col".into(),
        auth: Auth::Inherit,
        settings,
        items,
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

fn workspace(settings: RequestSettings, collections: Vec<Collection>) -> Workspace {
    Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "ws".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings,
        collections,
        examples: Default::default(),
        extra: Extra::new(),
    }
}

/// Writes `ws` under `dir` in the on-disk workspace layout.
fn write_workspace(dir: &Path, ws: &Workspace) {
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(ws, dir, &mut index).unwrap();
}

/// Opens `dir` from sync code (on its own thread, so callers may be inside a runtime).
fn open(engine: &Engine, dir: &Path) -> WorkspaceSnapshot {
    thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(engine.open_workspace(dir))
                .unwrap()
        })
        .join()
        .unwrap()
    })
}

/// Workspace whose only request `req` sits in collection → folder; returns the engine
/// with that workspace opened.
fn open_nested(
    dir: &Path,
    ws_settings: RequestSettings,
    col_settings: RequestSettings,
    folder_settings: RequestSettings,
    req: &Request,
) -> Engine {
    let ws = workspace(
        ws_settings,
        vec![collection(
            col_settings,
            vec![Item::Folder(folder(
                folder_settings,
                vec![Item::Request(req.clone())],
            ))],
        )],
    );
    write_workspace(dir, &ws);
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let opened = open(&engine, dir);
    assert_eq!(opened.tree.name, ws.name);
    engine
}

/// The file under `dir` (recursive) that parses as a `Request` with `id`;
/// no assumption about file names.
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

// ---------- result helpers (no Debug bound on ExecutionResult) ----------

fn completed(r: Result<ExecutionResult, EngineError>) -> (Response, SentRequest) {
    match r {
        Ok(ExecutionResult::Completed { response, sent, .. }) => (response, sent),
        Ok(ExecutionResult::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

fn error_code(r: Result<ExecutionResult, EngineError>) -> String {
    match r {
        Err(e) => e.code().to_string(),
        Ok(ExecutionResult::Completed { response, .. }) => {
            panic!("expected error, got status {}", response.status)
        }
        Ok(ExecutionResult::Cancelled) => panic!("expected error, got Cancelled"),
    }
}

fn memory_body(response: &Response) -> &[u8] {
    match &response.body {
        ResponseBody::Memory(bytes) => bytes,
        ResponseBody::File(path) => panic!("unexpected spill to {}", path.display()),
    }
}

// ---------- open, inherit, resolve, execute ----------

#[test]
fn request_timeout_beats_workspace_timeout_in_blocking_call() {
    let (base, _rx) = serve(vec![(Duration::from_secs(1), OK)]);
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/slow"));
    req.settings = timeout(100);
    let engine = open_nested(
        dir.path(),
        timeout(5000),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let code =
        error_code(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

#[test]
fn request_without_settings_inherits_folder_timeout() {
    let (base, _rx) = serve(vec![(Duration::from_secs(1), OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/slow"));
    let engine = open_nested(
        dir.path(),
        timeout(5000),
        RequestSettings::default(),
        timeout(100),
        &req,
    );
    let code =
        error_code(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

#[test]
fn request_without_settings_inherits_workspace_timeout() {
    let (base, _rx) = serve(vec![(Duration::from_secs(1), OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/slow"));
    let engine = open_nested(
        dir.path(),
        timeout(100),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let code =
        error_code(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

#[test]
fn request_without_settings_inherits_collection_follow_redirects_false() {
    let (base, _rx) = serve(vec![(Duration::ZERO, FOUND)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/start"));
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        no_redirects(),
        RequestSettings::default(),
        &req,
    );
    let (response, _) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 302);
    assert!(response.redirects.is_empty());
}

#[test]
fn folder_setting_overrides_collection_setting() {
    let (base, _rx) = serve(vec![(Duration::ZERO, FOUND), (Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/start"));
    let follow = RequestSettings {
        follow_redirects: Some(true),
        ..RequestSettings::default()
    };
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        no_redirects(),
        follow,
        &req,
    );
    let (response, _) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(response.redirects.len(), 1);
}

#[test]
fn defaults_follow_redirects() {
    let (base, rx) = serve(vec![(Duration::ZERO, FOUND), (Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/start"));
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let (response, _) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(response.redirects.len(), 1);
    assert_eq!(response.redirects[0].status, 302);
    let _first = recv(&rx);
    let second = recv(&rx);
    assert!(second.starts_with(b"GET /final "));
}

#[test]
fn defaults_cap_redirects_at_ten() {
    let base = serve_hops();
    let dir = tempfile::tempdir().unwrap();
    let mut ten = request("GET", &format!("{base}/hop/10"));
    ten.name = "ten".into();
    let mut eleven = request("GET", &format!("{base}/hop/11"));
    eleven.name = "eleven".into();
    let ws = workspace(
        RequestSettings::default(),
        vec![collection(
            RequestSettings::default(),
            vec![Item::Request(ten.clone()), Item::Request(eleven.clone())],
        )],
    );
    write_workspace(dir.path(), &ws);
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    open(&engine, dir.path());

    let (response, _) =
        completed(engine.execute_blocking(ten.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(response.redirects.len(), 10);
    let over = engine.execute_blocking(eleven.id, Default::default(), CancellationToken::new());
    assert!(
        !matches!(
            over,
            Ok(ExecutionResult::Completed { ref response, .. }) if response.status == 200
        ),
        "11 redirects must not end in 200"
    );
}

#[test]
fn binary_body_path_resolves_against_workspace_root() {
    let (base, rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("POST", &format!("{base}/upload"));
    req.body = Body::binary("data/a.bin");
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let bytes: Vec<u8> = (0u8..=255).chain([0, 0xff, 0x0d, 0x0a]).collect();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(dir.path().join("data/a.bin"), &bytes).unwrap();

    let (response, _) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(body_of(&recv(&rx)), bytes.as_slice());
}

#[test]
fn standalone_request_file_resolves_relative_paths_against_its_directory() {
    let (base, rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let loose = dir.path().join("loose");
    fs::create_dir_all(loose.join("data")).unwrap();
    let bytes = b"standalone \x00\x01\x02 bytes".to_vec();
    fs::write(loose.join("data/a.bin"), &bytes).unwrap();
    let mut req = request("POST", &format!("{base}/upload"));
    req.body = Body::binary("data/a.bin");
    let file = loose.join("x.req.yaml");
    fs::write(&file, to_yaml(&req).unwrap()).unwrap();

    // cwd is the crate dir, so a cwd-relative resolution would miss `data/a.bin`.
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_request_file(&file).unwrap();
    assert_eq!(id, req.id);
    let (response, _) =
        completed(engine.execute_blocking(id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(body_of(&recv(&rx)), bytes.as_slice());
}

#[test]
fn request_file_inside_workspace_uses_workspace_settings() {
    let (base, _rx) = serve(vec![(Duration::from_secs(1), OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/slow"));
    let ws = workspace(
        timeout(100),
        vec![collection(
            RequestSettings::default(),
            vec![Item::Request(req.clone())],
        )],
    );
    write_workspace(dir.path(), &ws);
    let file = find_request_file(dir.path(), req.id).expect("saved request file");

    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_request_file(&file).unwrap();
    assert_eq!(id, req.id);
    let code =
        error_code(engine.execute_blocking(id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

#[test]
fn success_returns_response_and_sent_headers() {
    let (base, rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/hello"));
    req.headers = vec![KeyValue::new("X-Test", "yes")];
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let (response, sent) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert_eq!(memory_body(&response), b"ok");
    assert_eq!(sent.method, "GET");
    assert!(
        sent.headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("x-test") && h.value == "yes")
    );
    let raw = recv(&rx);
    assert!(raw.starts_with(b"GET /hello "));
    let head = String::from_utf8_lossy(&raw[..find(&raw, b"\r\n\r\n").unwrap()]).into_owned();
    assert!(head.split("\r\n").skip(1).any(|line| {
        line.split_once(':')
            .is_some_and(|(k, v)| k.eq_ignore_ascii_case("x-test") && v.trim() == "yes")
    }));
}

#[test]
fn create_workspace_then_open_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let created = engine
        .create_workspace_blocking(dir.path(), "demo")
        .unwrap();
    assert_eq!(created.tree.name, "demo");
    assert!(dir.path().join("sendrook.yaml").is_file());
    let opened = open(
        &Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap(),
        dir.path(),
    );
    assert_eq!(opened.tree, created.tree);
}

/// A same-id copy the workspace does not load is sent as its own standalone file.
#[test]
fn copy_of_workspace_request_file_sends_the_copy() {
    let (base, rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", "http://127.0.0.1:1/original");
    let ws = workspace(
        RequestSettings::default(),
        vec![collection(
            RequestSettings::default(),
            vec![Item::Request(req.clone())],
        )],
    );
    write_workspace(dir.path(), &ws);
    let original = find_request_file(dir.path(), req.id).expect("saved request file");
    let mut copy = req.clone();
    copy.url = format!("{base}/copy");
    let copy_path = original.with_file_name("zz-copy.req.yaml");
    fs::write(&copy_path, to_yaml(&copy).unwrap()).unwrap();

    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_request_file(&copy_path).unwrap();
    assert_eq!(id, req.id);
    let (response, _) =
        completed(engine.execute_blocking(id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    assert!(recv(&rx).starts_with(b"GET /copy "));
}

/// A `.req.yaml` under the root but outside `collections/` is standalone: defaults,
/// not the workspace's 100 ms timeout.
#[test]
fn request_file_outside_collections_uses_default_settings() {
    let (base, _rx) = serve(vec![(Duration::from_millis(300), OK)]);
    let dir = tempfile::tempdir().unwrap();
    write_workspace(dir.path(), &workspace(timeout(100), vec![]));
    let req = request("GET", &format!("{base}/loose"));
    let file = dir.path().join("loose.req.yaml");
    fs::write(&file, to_yaml(&req).unwrap()).unwrap();

    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_request_file(&file).unwrap();
    assert_eq!(id, req.id);
    let (response, _) =
        completed(engine.execute_blocking(id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
}

/// A request reached through a symlinked collection directory inside the workspace
/// still belongs to the workspace: its settings (100 ms timeout) apply.
#[cfg(unix)]
#[test]
fn request_file_through_symlinked_collection_uses_workspace_settings() {
    let (base, _rx) = serve(vec![(Duration::from_secs(1), OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/slow"));
    let ws = workspace(
        timeout(100),
        vec![collection(
            RequestSettings::default(),
            vec![Item::Request(req.clone())],
        )],
    );
    write_workspace(dir.path(), &ws);
    let file = find_request_file(dir.path(), req.id).expect("saved request file");
    let col_dir = file.parent().unwrap().to_path_buf();
    let moved = dir.path().join("moved");
    fs::rename(&col_dir, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &col_dir).unwrap();

    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let id = engine.open_request_file(&file).unwrap();
    assert_eq!(id, req.id);
    let code =
        error_code(engine.execute_blocking(id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

#[test]
fn disabled_params_and_headers_are_not_sent() {
    let (base, rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/q"));
    req.params = vec![
        KeyValue::new("on", "1"),
        KeyValue {
            enabled: false,
            ..KeyValue::new("off", "2")
        },
    ];
    req.headers = vec![
        KeyValue::new("X-On", "1"),
        KeyValue {
            enabled: false,
            ..KeyValue::new("X-Off", "2")
        },
    ];
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let (response, _) =
        completed(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(response.status, 200);
    let raw = recv(&rx);
    let head = String::from_utf8_lossy(&raw[..find(&raw, b"\r\n\r\n").unwrap()]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap();
    assert!(request_line.contains("on=1"), "{request_line}");
    assert!(!request_line.contains("off"), "{request_line}");
    let names: Vec<String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, _)| k.to_ascii_lowercase())
        .collect();
    assert!(names.iter().any(|n| n == "x-on"), "{names:?}");
    assert!(!names.iter().any(|n| n == "x-off"), "{names:?}");
}

async fn execute_then_drop_engine() {
    let (base, _rx) = serve(vec![(Duration::ZERO, OK)]);
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/async"));
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let (response, _) = completed(
        engine
            .execute(req.id, Default::default(), CancellationToken::new())
            .await,
    );
    assert_eq!(response.status, 200);
    drop(engine); // must not panic inside an async context
}

#[tokio::test]
async fn execute_awaited_then_engine_dropped_in_current_thread_runtime() {
    execute_then_drop_engine().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn execute_awaited_then_engine_dropped_in_multi_thread_runtime() {
    execute_then_drop_engine().await;
}

#[tokio::test]
async fn execute_blocking_inside_runtime_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", "http://127.0.0.1:1/never");
    let engine = open_nested(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    let code =
        error_code(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "engine.blocking_in_async");
    drop(engine);
}
