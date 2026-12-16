//! Extra engine checks for clauses not asserted literally in `execute.rs`:
//! collection → workspace inheritance of `timeout_ms`, the 10 MB spill default
//! reaching the transport, and the success shape `{ response, sent, warnings }`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Id, Item, Request, RequestSettings,
    ResponseBody, Workspace,
};

const SPILL_DEFAULT: usize = 10 * 1024 * 1024;

/// Answers one connection: reads the head, waits `delay`, writes `response`.
fn serve_once(delay: Duration, response: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        read_head(&mut stream);
        thread::sleep(delay);
        let _ = stream.write_all(&response);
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

fn ok_with_body(len: usize) -> Vec<u8> {
    let mut r = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n")
        .into_bytes();
    r.resize(r.len() + len, b'x');
    r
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
        name: "req".into(),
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

fn timeout(ms: u64) -> RequestSettings {
    RequestSettings {
        timeout_ms: Some(ms),
        ..RequestSettings::default()
    }
}

/// Saves workspace(`ws_settings`) → collection(`col_settings`) → `req` and opens it.
fn open_ws(
    dir: &Path,
    ws_settings: RequestSettings,
    col_settings: RequestSettings,
    req: &Request,
) -> Engine {
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "ws".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: ws_settings,
        collections: vec![Collection {
            variables: vec![],
            headers: vec![],
            id: Id::new(),
            name: "col".into(),
            auth: Auth::Inherit,
            settings: col_settings,
            items: vec![Item::Request(req.clone())],
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(&ws, dir, &mut index).unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(engine.open_workspace(dir))
        .unwrap();
    engine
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

fn body_kind(r: Result<ExecutionResult, EngineError>) -> ResponseBody {
    match r {
        Ok(ExecutionResult::Completed { response, .. }) => {
            assert_eq!(response.status, 200);
            response.body
        }
        Ok(ExecutionResult::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

/// Request and folder unset → collection value (100 ms) beats workspace (5 s).
#[test]
fn ac10_request_inherits_collection_timeout_over_workspace() {
    let base = serve_once(Duration::from_secs(1), ok_with_body(2));
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/slow"));
    let engine = open_ws(dir.path(), timeout(5000), timeout(100), &req);
    let code =
        error_code(engine.execute_blocking(req.id, Default::default(), CancellationToken::new()));
    assert_eq!(code, "http.timeout");
}

/// Nothing set anywhere → spill default 10 MB: exactly 10 MiB stays in memory.
#[test]
fn ac10_default_spill_keeps_ten_mib_in_memory() {
    let base = serve_once(Duration::ZERO, ok_with_body(SPILL_DEFAULT));
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/big"));
    let engine = open_ws(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    match body_kind(engine.execute_blocking(req.id, Default::default(), CancellationToken::new())) {
        ResponseBody::Memory(bytes) => assert_eq!(bytes.len(), SPILL_DEFAULT),
        ResponseBody::File(p) => panic!("spilled at the threshold: {}", p.display()),
    }
}

/// Nothing set anywhere → one byte over 10 MiB spills to a file.
#[test]
fn ac10_default_spill_moves_body_over_ten_mib_to_file() {
    let base = serve_once(Duration::ZERO, ok_with_body(SPILL_DEFAULT + 1));
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/bigger"));
    let engine = open_ws(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    match body_kind(engine.execute_blocking(req.id, Default::default(), CancellationToken::new())) {
        ResponseBody::File(p) => {
            let len = std::fs::metadata(&p).unwrap().len();
            let _ = std::fs::remove_file(&p);
            assert_eq!(len, (SPILL_DEFAULT + 1) as u64);
        }
        ResponseBody::Memory(b) => panic!("not spilled: {} bytes in memory", b.len()),
    }
}

/// Success is `Completed { response, sent, warnings: Vec<Diagnostic> }`.
#[test]
fn ac10_success_has_response_sent_and_warnings() {
    let base = serve_once(Duration::ZERO, ok_with_body(2));
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/ok"));
    let engine = open_ws(
        dir.path(),
        RequestSettings::default(),
        RequestSettings::default(),
        &req,
    );
    match engine.execute_blocking(req.id, Default::default(), CancellationToken::new()) {
        Ok(ExecutionResult::Completed {
            response,
            sent,
            warnings,
            ..
        }) => {
            let warnings: Vec<sendrook_model::Diagnostic> = warnings;
            assert_eq!(response.status, 200);
            assert_eq!(sent.method, "GET");
            assert!(sent.url.ends_with("/ok"), "sent url: {}", sent.url);
            assert!(warnings.is_empty(), "{warnings:?}");
        }
        Ok(ExecutionResult::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}
