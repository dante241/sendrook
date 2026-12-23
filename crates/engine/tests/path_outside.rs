//! Files a workspace refers to (binary body, multipart file, client certificate)
//! must resolve inside the workspace root unless the user allows otherwise; the
//! check runs before any connection is opened. Picked files are stored relative
//! to the root. Local servers only.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, ClientCert, Collection, Extra, Id, Item, MultipartPart,
    PartValue, Request, RequestSettings, UserSettings, Workspace,
};

const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok";

// ---------- local servers ----------

/// Answers every connection with `OK`; returns the base URL.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            read_request(&mut stream);
            let _ = stream.write_all(OK);
            let _ = stream.flush();
        }
    });
    base
}

/// Head up to CRLFCRLF plus a `Content-Length` body.
fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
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

/// A listener nobody serves; `connections` tells whether anyone connected.
struct Silent(TcpListener);

impl Silent {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        Silent(listener)
    }

    fn url(&self) -> String {
        format!("http://{}/upload", self.0.local_addr().unwrap())
    }

    fn connections(&self) -> usize {
        let mut n = 0;
        loop {
            match self.0.accept() {
                Ok(_) => n += 1,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return n,
                Err(e) => panic!("accept failed: {e}"),
            }
        }
    }
}

// ---------- fixtures ----------

/// `<tmp>/ws` (the workspace root, with `data/a.bin`) next to `<tmp>/outside`
/// (with `s.bin`, `cert.pem`, `key.pem`).
struct Layout {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

fn layout() -> Layout {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(root.join("data/a.bin"), b"inside \x00\x01 bytes").unwrap();
    fs::write(outside.join("s.bin"), b"secret").unwrap();
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["client".to_owned()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    fs::write(outside.join("cert.pem"), cert.pem()).unwrap();
    fs::write(outside.join("key.pem"), key.serialize_pem()).unwrap();
    Layout {
        _tmp: tmp,
        root,
        outside,
    }
}

/// `POST url` with `body`; a 5 s timeout so a request that wrongly reaches a
/// silent server fails instead of hanging.
fn request(url: &str, body: Body) -> Request {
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
        method: "POST".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body,
        auth: Auth::Inherit,
        settings: RequestSettings {
            timeout_ms: Some(5000),
            ..RequestSettings::default()
        },
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

/// Saves a workspace at `root` (settings `ws_settings`) holding `req`, opens it.
async fn open_with(root: &Path, ws_settings: RequestSettings, req: &Request) -> Engine {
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
            settings: RequestSettings::default(),
            items: vec![Item::Request(req.clone())],
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(&ws, root, &mut index).unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine.open_workspace(root).await.unwrap();
    engine
}

fn allow_outside() -> UserSettings {
    UserSettings {
        allow_outside_workspace: true,
        ..UserSettings::default()
    }
}

fn cert_settings(cert: &str, key: &str) -> RequestSettings {
    RequestSettings {
        client_cert: Some(ClientCert::new(cert, key)),
        ..RequestSettings::default()
    }
}

fn multipart_file(path: &str) -> Body {
    Body::multipart(vec![MultipartPart::new("f", PartValue::file(path, None))])
}

/// Every way a workspace can point outside its root, as (label, body, workspace settings).
fn outside_cases(l: &Layout) -> Vec<(&'static str, Body, RequestSettings)> {
    let abs = l.outside.join("s.bin").to_string_lossy().into_owned();
    let mut cases = vec![
        (
            "relative ..",
            Body::binary("../outside/s.bin"),
            RequestSettings::default(),
        ),
        ("absolute", Body::binary(abs), RequestSettings::default()),
        (
            "multipart file",
            multipart_file("../outside/s.bin"),
            RequestSettings::default(),
        ),
        (
            "workspace client cert",
            Body::None,
            cert_settings("../outside/cert.pem", "../outside/key.pem"),
        ),
    ];
    if cfg!(unix) {
        cases.push((
            "symlink",
            Body::binary("data/link"),
            RequestSettings::default(),
        ));
    }
    cases
}

#[cfg(unix)]
fn link_out(l: &Layout) {
    std::os::unix::fs::symlink(l.outside.join("s.bin"), l.root.join("data/link")).unwrap();
}

#[cfg(not(unix))]
fn link_out(_: &Layout) {}

/// Case `i` of [`outside_cases`] on a fresh layout, or `None` past the last.
fn outside_case(i: usize) -> Option<(Layout, &'static str, Body, RequestSettings)> {
    let l = layout();
    link_out(&l);
    let (label, body, ws_settings) = outside_cases(&l).into_iter().nth(i)?;
    Some((l, label, body, ws_settings))
}

async fn send(engine: &Engine, id: Id) -> Result<ExecutionResult, EngineError> {
    engine
        .execute(id, Default::default(), CancellationToken::new())
        .await
}

fn assert_path_outside(r: Result<ExecutionResult, EngineError>, label: &str) {
    match r {
        Err(e) => {
            assert_eq!(e.code(), "workspace.path_outside", "{label}");
            assert!(
                e.args().get("path").is_some_and(|p| !p.is_empty()),
                "{label}: path detail"
            );
        }
        Ok(_) => panic!("{label}: expected workspace.path_outside"),
    }
}

fn assert_sent(r: Result<ExecutionResult, EngineError>, label: &str) {
    match r {
        Ok(ExecutionResult::Completed { response, .. }) => {
            assert_eq!(response.status, 200, "{label}");
        }
        Ok(ExecutionResult::Cancelled) => panic!("{label}: unexpected Cancelled"),
        Err(e) => panic!("{label}: unexpected error {}: {e}", e.code()),
    }
}

// ---------- send ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac19a_binary_body_inside_root_is_sent() {
    let l = layout();
    let req = request(&format!("{}/upload", serve()), Body::binary("data/a.bin"));
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    assert_sent(send(&engine, req.id).await, "data/a.bin");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19b_ac19c_ac19d_ac19e_paths_outside_root_fail_before_connecting() {
    for i in 0.. {
        let Some((l, label, body, ws_settings)) = outside_case(i) else {
            break;
        };
        let server = Silent::new();
        let req = request(&server.url(), body);
        let engine = open_with(&l.root, ws_settings, &req).await;
        assert_path_outside(send(&engine, req.id).await, label);
        assert_eq!(server.connections(), 0, "{label}: no connection opened");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19e_request_level_client_cert_outside_root_fails() {
    let l = layout();
    let server = Silent::new();
    let mut req = request(&server.url(), Body::None);
    req.settings.client_cert = Some(ClientCert::new("../outside/cert.pem", "../outside/key.pem"));
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    assert_path_outside(send(&engine, req.id).await, "request client cert");
    assert_eq!(server.connections(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19f_allow_outside_workspace_sends_every_case() {
    let base = serve();
    for i in 0.. {
        let Some((l, label, body, ws_settings)) = outside_case(i) else {
            break;
        };
        let req = request(&format!("{base}/upload"), body);
        let engine = open_with(&l.root, ws_settings, &req).await;
        engine
            .set_user_settings_checked(allow_outside(), engine.user_settings_snapshot().revision)
            .unwrap();
        assert_sent(send(&engine, req.id).await, label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19g_user_level_client_cert_outside_root_is_allowed() {
    let l = layout();
    let req = request(&format!("{}/upload", serve()), Body::None);
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    engine
        .set_user_settings_checked(
            UserSettings {
                defaults: cert_settings(
                    &l.outside.join("cert.pem").to_string_lossy(),
                    &l.outside.join("key.pem").to_string_lossy(),
                ),
                ..UserSettings::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    assert_sent(send(&engine, req.id).await, "user client cert");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19h_missing_file_inside_root_is_read_file_error() {
    let l = layout();
    let req = request(
        &format!("{}/upload", serve()),
        Body::binary("data/missing.bin"),
    );
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    match send(&engine, req.id).await {
        Err(e) => assert_eq!(e.code(), "http.read_file"),
        Ok(_) => panic!("expected http.read_file"),
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn dangling_symlink_out_of_root_fails_before_connecting() {
    for target in ["nope.bin", "none/nope.bin"] {
        let l = layout();
        std::os::unix::fs::symlink(l.outside.join(target), l.root.join("data/dangling")).unwrap();
        let server = Silent::new();
        let req = request(&server.url(), Body::binary("data/dangling"));
        let engine = open_with(&l.root, RequestSettings::default(), &req).await;
        assert_path_outside(send(&engine, req.id).await, target);
        assert_eq!(server.connections(), 0, "{target}: no connection opened");
    }
}

/// A multipart file picked through a link is read from the link's target but still named
/// and typed after the picked file.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn multipart_file_via_link_keeps_the_picked_name_and_type() {
    let l = layout();
    fs::write(l.root.join("data/sha256-abc"), b"png bytes").unwrap();
    std::os::unix::fs::symlink("sha256-abc", l.root.join("data/avatar.png")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/upload", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let got = read_request(&mut stream);
        stream.write_all(OK).unwrap();
        got
    });
    let req = request(&url, multipart_file("data/avatar.png"));
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    assert_sent(send(&engine, req.id).await, "multipart link");

    let got = String::from_utf8_lossy(&server.join().unwrap()).into_owned();
    assert!(got.contains("filename=\"avatar.png\""), "{got}");
    assert!(got.contains("Content-Type: image/png"), "{got}");
    assert!(got.contains("png bytes"), "{got}");
}

/// The transport reads the file the check resolved, not the link (which could be
/// re-pointed in between): a link to a missing file inside the root fails on the target.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn checked_files_are_read_by_their_resolved_path() {
    // The client certificate is only read for a TLS connection.
    let host = serve().replace("http://", "");
    let cases = [
        (
            "binary",
            "http",
            Body::binary("data/later"),
            RequestSettings::default(),
        ),
        (
            "multipart",
            "http",
            multipart_file("data/later"),
            RequestSettings::default(),
        ),
        (
            "client cert",
            "https",
            Body::None,
            cert_settings("data/later", "data/later"),
        ),
    ];
    for (label, scheme, body, ws_settings) in cases {
        let l = layout();
        std::os::unix::fs::symlink("missing.bin", l.root.join("data/later")).unwrap();
        let req = request(&format!("{scheme}://{host}/upload"), body);
        let engine = open_with(&l.root, ws_settings, &req).await;
        let target = dunce::canonicalize(l.root)
            .unwrap()
            .join("data/missing.bin");
        match send(&engine, req.id).await {
            Err(e) => {
                assert_eq!(e.code(), "http.read_file", "{label}");
                assert_eq!(
                    e.args().get("path").map(String::as_str),
                    Some(target.to_string_lossy().as_ref()),
                    "{label}"
                );
            }
            Ok(_) => panic!("{label}: expected http.read_file"),
        }
    }
}
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn ac19i_windows_backslash_parent_is_blocked() {
    let l = layout();
    let server = Silent::new();
    let req = request(&server.url(), Body::binary("..\\outside\\s.bin"));
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    assert_path_outside(send(&engine, req.id).await, "..\\");
    assert_eq!(server.connections(), 0);
}

// ---------- workspace_relative_path ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac07e_picked_file_inside_root_is_relative_with_slashes() {
    let l = layout();
    fs::write(l.root.join("data/a.png"), b"png").unwrap();
    let req = request("http://127.0.0.1:1/", Body::None);
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    let rel = engine
        .workspace_relative_path(&l.root.join("data").join("a.png"))
        .await
        .unwrap();
    assert_eq!(rel, "data/a.png");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07h_picked_file_outside_root_is_refused_unless_allowed() {
    let l = layout();
    let req = request("http://127.0.0.1:1/", Body::None);
    let engine = open_with(&l.root, RequestSettings::default(), &req).await;
    let abs = dunce::canonicalize(l.outside.join("s.bin")).unwrap();

    match engine.workspace_relative_path(&abs).await {
        Err(e) => {
            assert_eq!(e.code(), "workspace.path_outside");
            assert!(e.args().get("path").is_some_and(|p| !p.is_empty()));
        }
        Ok(rel) => panic!("expected workspace.path_outside, got {rel}"),
    }

    engine
        .set_user_settings_checked(allow_outside(), engine.user_settings_snapshot().revision)
        .unwrap();
    let kept = engine.workspace_relative_path(&abs).await.unwrap();
    assert_eq!(kept, abs.to_string_lossy());
}
