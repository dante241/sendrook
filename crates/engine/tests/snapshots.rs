//! Response snapshots per tab (AC-08.a, AC-08.b, AC-08.i): every successful send
//! keeps the tab's current and previous snapshot, failed or cancelled sends leave
//! them as they were, and closing the tab's response releases both (spilled body
//! files included). Local servers only (127.0.0.1:0).

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Id, Item, Request, RequestSettings,
    ResponseSource, ResponseView, TextMode, Workspace,
};

// ---------- local server ----------

/// Serves one connection per `(delay, response)` entry in order: reads the request
/// head, waits `delay`, writes `response`, closes.
fn serve(script: Vec<(Duration, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for (delay, response) in script {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            read_head(&mut stream);
            thread::sleep(delay);
            let _ = stream.write_all(&response);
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

fn http_ok(body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// A base URL nothing listens on: every request to it fails to connect.
fn refused() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    base
}

// ---------- workspace ----------

fn request(url: &str, settings: RequestSettings) -> Request {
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
        settings,
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

/// Opens a workspace under `dir` holding `requests` in one collection.
async fn open(dir: &Path, requests: &[Request]) -> Engine {
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "ws".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections: vec![Collection {
            variables: vec![],
            headers: vec![],
            id: Id::new(),
            name: "col".into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            items: requests.iter().cloned().map(Item::Request).collect(),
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
    engine.open_workspace(dir).await.unwrap();
    engine
}

// ---------- helpers ----------

async fn send(engine: &Engine, tab: &str, id: Id) -> ResponseView {
    match engine
        .send_for_tab(tab, id, Default::default(), CancellationToken::new())
        .await
    {
        Ok(Some(view)) => view,
        Ok(None) => panic!("unexpected cancel"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

fn err<T>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

/// The whole text of the tab's current response, as raw display lines.
async fn body_text(engine: &Engine, tab: &str) -> String {
    let page = engine
        .response_text(tab, TextMode::Raw, 0, 1000)
        .await
        .unwrap();
    page.lines.join("\n")
}

/// Pseudo-random hex text of `len` bytes, distinct per `seed`.
fn noise(seed: &str, len: usize) -> Vec<u8> {
    let mut state: u64 = seed.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    });
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.extend_from_slice(format!("{:016x}", state).as_bytes());
    }
    out.truncate(len);
    out
}

/// Regular files at any depth under the system temp dir and `extra` holding exactly
/// `body`; symlinks are not followed, unreadable directories are skipped.
fn files_holding(body: &[u8], extra: &Path) -> BTreeSet<PathBuf> {
    fn walk(dir: &Path, body: &[u8], out: &mut BTreeSet<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                walk(&entry.path(), body, out);
            } else if kind.is_file()
                && entry.metadata().is_ok_and(|m| m.len() == body.len() as u64)
                && fs::read(entry.path()).is_ok_and(|bytes| bytes == body)
            {
                out.insert(entry.path());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&std::env::temp_dir(), body, &mut out);
    walk(extra, body, &mut out);
    out
}

fn existing(paths: &BTreeSet<PathBuf>) -> Vec<&PathBuf> {
    paths.iter().filter(|p| p.exists()).collect()
}

// ---------- AC-08.a ----------

#[tokio::test]
async fn ac_08_a_second_success_points_previous_at_first() {
    let _serial = crate::serial_guard();
    let base = serve(vec![
        (Duration::ZERO, http_ok(b"one")),
        (Duration::ZERO, http_ok(b"two")),
        (Duration::ZERO, http_ok(b"three")),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/r"), RequestSettings::default());
    let engine = open(dir.path(), std::slice::from_ref(&req)).await;

    let first = send(&engine, "tab", req.id).await;
    assert_eq!(
        first.previous_snapshot_id, None,
        "first send has no previous"
    );
    assert_eq!(first.source, ResponseSource::Live);

    let second = send(&engine, "tab", req.id).await;
    assert_ne!(
        second.snapshot_id, first.snapshot_id,
        "each send is a new snapshot"
    );
    assert_eq!(second.previous_snapshot_id, Some(first.snapshot_id));
    assert_eq!(second.source, ResponseSource::Live);

    let third = send(&engine, "tab", req.id).await;
    assert_ne!(third.snapshot_id, second.snapshot_id);
    assert_eq!(third.previous_snapshot_id, Some(second.snapshot_id));
    assert_eq!(body_text(&engine, "tab").await, "three");
}

#[tokio::test]
async fn ac_08_a_previous_is_kept_per_tab() {
    let _serial = crate::serial_guard();
    let base = serve(vec![
        (Duration::ZERO, http_ok(b"a1")),
        (Duration::ZERO, http_ok(b"b1")),
        (Duration::ZERO, http_ok(b"a2")),
        (Duration::ZERO, http_ok(b"b2")),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let req = request(&format!("{base}/r"), RequestSettings::default());
    let engine = open(dir.path(), std::slice::from_ref(&req)).await;

    let a1 = send(&engine, "tab-a", req.id).await;
    let b1 = send(&engine, "tab-b", req.id).await;
    assert_eq!(
        b1.previous_snapshot_id, None,
        "another tab's send is not a previous"
    );
    let a2 = send(&engine, "tab-a", req.id).await;
    assert_eq!(a2.previous_snapshot_id, Some(a1.snapshot_id));
    let b2 = send(&engine, "tab-b", req.id).await;
    assert_eq!(b2.previous_snapshot_id, Some(b1.snapshot_id));
}

// ---------- AC-08.b ----------

#[tokio::test]
async fn ac_08_b_failed_send_keeps_current_and_previous() {
    let _serial = crate::serial_guard();
    let base = serve(vec![
        (Duration::ZERO, http_ok(b"one")),
        (Duration::ZERO, http_ok(b"two")),
        (Duration::ZERO, http_ok(b"three")),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let ok = request(&format!("{base}/ok"), RequestSettings::default());
    let failing = request(&format!("{}/down", refused()), RequestSettings::default());
    let engine = open(dir.path(), &[ok.clone(), failing.clone()]).await;

    send(&engine, "tab", ok.id).await;
    let second = send(&engine, "tab", ok.id).await;

    match engine
        .send_for_tab(
            "tab",
            failing.id,
            Default::default(),
            CancellationToken::new(),
        )
        .await
    {
        Err(_) => {}
        Ok(r) => panic!("expected the send to fail, got {r:?}"),
    }
    assert_eq!(
        body_text(&engine, "tab").await,
        "two",
        "a failed send leaves the current response"
    );

    let third = send(&engine, "tab", ok.id).await;
    assert_eq!(
        third.previous_snapshot_id,
        Some(second.snapshot_id),
        "a failed send does not rotate the snapshots"
    );
}

#[tokio::test]
async fn ac_08_b_cancelled_send_keeps_current_and_previous() {
    let _serial = crate::serial_guard();
    let base = serve(vec![
        (Duration::ZERO, http_ok(b"one")),
        (Duration::ZERO, http_ok(b"two")),
        (Duration::ZERO, http_ok(b"three")),
    ]);
    let slow = serve(vec![(Duration::from_secs(3), http_ok(b"late"))]);
    let dir = tempfile::tempdir().unwrap();
    let ok = request(&format!("{base}/ok"), RequestSettings::default());
    let cancelled = request(&format!("{slow}/slow"), RequestSettings::default());
    let engine = open(dir.path(), &[ok.clone(), cancelled.clone()]).await;

    send(&engine, "tab", ok.id).await;
    let second = send(&engine, "tab", ok.id).await;

    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    match engine
        .send_for_tab("tab", cancelled.id, Default::default(), cancel)
        .await
    {
        Ok(None) => {}
        Ok(Some(v)) => panic!("expected cancel, got status {}", v.status),
        Err(e) => panic!("expected cancel, got {}", e.code()),
    }
    assert_eq!(
        body_text(&engine, "tab").await,
        "two",
        "a cancelled send leaves the current response"
    );

    let third = send(&engine, "tab", ok.id).await;
    assert_eq!(
        third.previous_snapshot_id,
        Some(second.snapshot_id),
        "a cancelled send does not rotate the snapshots"
    );
}

// ---------- AC-08.i ----------

#[tokio::test]
async fn ac_08_i_close_releases_current_and_previous_and_their_spilled_files() {
    let _serial = crate::serial_guard();
    let first = noise(&Id::new().to_string(), 64 * 1024 + 17);
    let second = noise(&Id::new().to_string(), 64 * 1024 + 29);
    let base = serve(vec![
        (Duration::ZERO, http_ok(&first)),
        (Duration::ZERO, http_ok(&second)),
        (Duration::ZERO, http_ok(b"after")),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let req = request(
        &format!("{base}/spill"),
        RequestSettings {
            spill_bytes: Some(1024),
            ..RequestSettings::default()
        },
    );
    let engine = open(dir.path(), std::slice::from_ref(&req)).await;
    let ws = dir.path();

    send(&engine, "tab", req.id).await;
    let spilled_first = files_holding(&first, ws);
    assert!(!spilled_first.is_empty(), "first body spilled to disk");

    send(&engine, "tab", req.id).await;
    let spilled_second = files_holding(&second, ws);
    assert!(!spilled_second.is_empty(), "second body spilled to disk");
    assert_eq!(
        existing(&spilled_first).len(),
        spilled_first.len(),
        "the previous snapshot keeps its body until released"
    );

    engine.close_response("tab");
    let left = existing(&spilled_first);
    assert!(
        left.is_empty(),
        "previous snapshot files kept after close: {left:?}"
    );
    let left = existing(&spilled_second);
    assert!(
        left.is_empty(),
        "current snapshot files kept after close: {left:?}"
    );

    let closed = err(engine.response_text("tab", TextMode::Raw, 0, 10).await);
    let never_sent = err(engine.response_text("other", TextMode::Raw, 0, 10).await);
    assert_eq!(closed.code(), never_sent.code(), "nothing left for the tab");

    let after = send(&engine, "tab", req.id).await;
    assert_eq!(
        after.previous_snapshot_id, None,
        "close released the snapshots the next send could point at"
    );
}
