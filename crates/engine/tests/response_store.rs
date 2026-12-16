//! Responses kept per tab: `send_for_tab` stores the body (spilled files included),
//! pages/bytes/search/save read it back in bounded chunks, and replacing or closing
//! a tab's response deletes its spilled files. Local servers only (127.0.0.1:0).

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::cookie::parse_set_cookie;
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Id, Item, Request, RequestSettings,
    ResponseView, SearchQuery, TextMode, Workspace,
};

/// Largest payload any response command may return.
const MAX_PAYLOAD: usize = 2 * 1024 * 1024;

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

/// `200 OK` with `extra_headers` (each `Name: value\r\n`) and `body`.
fn http_ok(content_type: &str, extra_headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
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

/// A single request to `url` in a fresh workspace.
async fn open_one(dir: &Path, url: &str, settings: RequestSettings) -> (Engine, Id) {
    let req = request(url, settings);
    let engine = open(dir, std::slice::from_ref(&req)).await;
    (engine, req.id)
}

fn small_spill() -> RequestSettings {
    RequestSettings {
        spill_bytes: Some(1024),
        ..RequestSettings::default()
    }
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
        Err(e) => e,
        Ok(_) => panic!("expected an error"),
    }
}

/// Text that gzip cannot shrink much: hex of a pseudo-random stream, unique per `seed`.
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

/// Serializes the tests of this file: spill files are observed as files appearing
/// and disappearing anywhere under the scanned roots.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Regular files at any depth under the system temp dir and `extra` whose size is in
/// `sizes`; symlinks are not followed, unreadable directories are skipped.
fn files_sized(sizes: &RangeInclusive<u64>, extra: &Path) -> BTreeSet<PathBuf> {
    fn walk(dir: &Path, sizes: &RangeInclusive<u64>, out: &mut BTreeSet<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                walk(&entry.path(), sizes, out);
            } else if kind.is_file() && entry.metadata().is_ok_and(|m| sizes.contains(&m.len())) {
                out.insert(entry.path());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&std::env::temp_dir(), sizes, &mut out);
    walk(extra, sizes, &mut out);
    out
}

/// Files in `after` that were not in `before`.
fn appeared(before: &BTreeSet<PathBuf>, after: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    after.difference(before).cloned().collect()
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

// ---------- AC-09.d ----------

#[tokio::test]
async fn ac_09_d_set_cookie_parsed_into_view_cookies() {
    let _serial = SERIAL.lock().await;
    let cookie = parse_set_cookie("sid=1; Path=/; HttpOnly").unwrap();
    assert_eq!(cookie.name, "sid");
    assert_eq!(cookie.value, "1");
    assert_eq!(cookie.path.as_deref(), Some("/"));
    assert!(cookie.http_only);

    let body = br#"{"ok":true}"#;
    let headers = "Set-Cookie: sid=1; Path=/; HttpOnly\r\nSet-Cookie: theme=dark\r\n";
    let base = serve(vec![(
        Duration::ZERO,
        http_ok("application/json", headers, body),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(dir.path(), &format!("{base}/c"), RequestSettings::default()).await;
    let view = send(&engine, "tab-c", id).await;
    assert!(
        view.cookies.contains(&cookie),
        "cookies: {:?}",
        view.cookies
    );
}

// ---------- AC-10.a ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac_10_a_fifty_mb_body_and_bounded_payloads() {
    let _serial = SERIAL.lock().await;
    const LEN: usize = 52_428_800;
    let prefix = br#"{"data":""#;
    let suffix = br#""}"#;
    let mut body = Vec::with_capacity(LEN);
    body.extend_from_slice(prefix);
    body.resize(LEN - suffix.len(), b'a');
    body.extend_from_slice(suffix);
    assert_eq!(body.len(), LEN);

    let base = serve(vec![(
        Duration::ZERO,
        http_ok("application/json", "", &body),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/big"),
        RequestSettings::default(),
    )
    .await;
    let view = send(&engine, "big", id).await;
    assert_eq!(view.body.len, 52_428_800);
    assert!(serde_json::to_vec(&view).unwrap().len() <= MAX_PAYLOAD);

    for mode in [TextMode::Raw, TextMode::Pretty] {
        for (start, count) in [(0, 200), (0, u32::MAX)] {
            let page = engine
                .response_text("big", mode, start, count)
                .await
                .unwrap();
            let size = serde_json::to_vec(&page).unwrap().len();
            assert!(size <= MAX_PAYLOAD, "{mode:?} page of {size} bytes");
        }
    }

    let bytes = engine.response_bytes("big", 0, u32::MAX).await.unwrap();
    assert!(bytes.len() <= MAX_PAYLOAD);

    let hits = engine
        .response_search(
            "big",
            SearchQuery {
                mode: TextMode::Raw,
                pattern: "a".into(),
                regex: false,
                case_sensitive: true,
            },
        )
        .await
        .unwrap();
    assert!(serde_json::to_vec(&hits).unwrap().len() <= MAX_PAYLOAD);
    engine.close_response("big");
}

// ---------- AC-10.d ----------

#[tokio::test]
async fn ac_10_d_search_returns_at_most_ten_thousand_hits() {
    let _serial = SERIAL.lock().await;
    let lines: Vec<String> = (0..20_000).map(|i| format!(r#"{{"id": {i}}}"#)).collect();
    let body = lines.join("\n");
    let base = serve(vec![(
        Duration::ZERO,
        http_ok("application/json", "", body.as_bytes()),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/ids"),
        RequestSettings::default(),
    )
    .await;
    send(&engine, "ids", id).await;

    let hits = engine
        .response_search(
            "ids",
            SearchQuery {
                mode: TextMode::Raw,
                pattern: r#""id":\s*\d+"#.into(),
                regex: true,
                case_sensitive: true,
            },
        )
        .await
        .unwrap();
    assert!(!hits.is_empty());
    assert!(hits.len() <= 10_000, "{} hits", hits.len());
    let re = regex::Regex::new(r#"^"id":\s*\d+$"#).unwrap();
    for hit in hits.iter().take(50) {
        let line = &lines[hit.line as usize];
        assert!(re.is_match(&line[hit.start as usize..hit.end as usize]));
    }
}

// ---------- AC-10.f ----------

#[tokio::test]
async fn ac_10_f_resend_and_close_delete_spilled_files() {
    let _serial = SERIAL.lock().await;
    let bodies: Vec<_> = (0..3)
        .map(|_| noise(&Id::new().to_string(), 64 * 1024))
        .collect();
    let wires: Vec<_> = bodies.iter().map(|b| gzip(b)).collect();
    // A spilled file holds the body as received or decoded: its size lies between.
    let sizes = wires.iter().map(Vec::len).min().unwrap() as u64..=bodies[0].len() as u64;
    assert!(*sizes.start() > 1024);
    let gz = "Content-Encoding: gzip\r\n";
    let base = serve(
        wires
            .iter()
            .map(|w| (Duration::ZERO, http_ok("text/plain", gz, w)))
            .collect(),
    );
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(dir.path(), &format!("{base}/spill"), small_spill()).await;
    let ws = dir.path();

    let mut spilled = Vec::new();
    for body in &bodies {
        let before = files_sized(&sizes, ws);
        let view = send(&engine, "spill", id).await;
        assert_eq!(view.body.len, body.len() as u64);
        let files = appeared(&before, &files_sized(&sizes, ws));
        assert!(!files.is_empty(), "body spilled to disk");
        spilled.push(files);
    }
    // The tab keeps its current and previous response; older ones are deleted.
    let left: Vec<_> = spilled[0].iter().filter(|p| p.exists()).collect();
    assert!(
        left.is_empty(),
        "files of a rotated-out response kept: {left:?}"
    );
    let gone: Vec<_> = spilled[1].iter().filter(|p| !p.exists()).collect();
    assert!(
        gone.is_empty(),
        "files of the previous response deleted: {gone:?}"
    );

    engine.close_response("spill");
    let left: Vec<_> = spilled[1..]
        .iter()
        .flatten()
        .filter(|p| p.exists())
        .collect();
    assert!(left.is_empty(), "files kept after close: {left:?}");
    let e = err(engine.response_text("spill", TextMode::Raw, 0, 10).await);
    assert_eq!(e.code(), "engine.no_response");
}

// ---------- AC-10.g ----------

#[tokio::test]
async fn ac_10_g_bad_regex() {
    let _serial = SERIAL.lock().await;
    let base = serve(vec![(Duration::ZERO, http_ok("text/plain", "", b"abc"))]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(dir.path(), &format!("{base}/r"), RequestSettings::default()).await;
    send(&engine, "r", id).await;
    let e = err(engine
        .response_search(
            "r",
            SearchQuery {
                mode: TextMode::Raw,
                pattern: "(unclosed".into(),
                regex: true,
                case_sensitive: true,
            },
        )
        .await);
    assert_eq!(e.code(), "engine.bad_regex");
    assert!(e.args().get("reason").is_some_and(|r| !r.is_empty()));
}

#[tokio::test]
async fn ac_10_g_tab_without_response() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _) = open_one(
        dir.path(),
        "http://127.0.0.1:9/",
        RequestSettings::default(),
    )
    .await;
    let query = SearchQuery {
        mode: TextMode::Raw,
        pattern: "x".into(),
        regex: false,
        case_sensitive: true,
    };
    let codes = [
        err(engine.response_text("none", TextMode::Raw, 0, 10).await).code(),
        err(engine.response_text("none", TextMode::Pretty, 0, 10).await).code(),
        err(engine.response_bytes("none", 0, 10).await).code(),
        err(engine.response_search("none", query).await).code(),
        err(engine
            .save_response_body("none", &dir.path().join("out.bin"))
            .await)
        .code(),
    ];
    assert!(
        codes.iter().all(|c| *c == "engine.no_response"),
        "{codes:?}"
    );
}

// ---------- contract ----------

#[tokio::test]
async fn cancelled_send_returns_none() {
    let _serial = SERIAL.lock().await;
    let base = serve(vec![(
        Duration::from_secs(3),
        http_ok("text/plain", "", b"late"),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/slow"),
        RequestSettings::default(),
    )
    .await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    match engine
        .send_for_tab("slow", id, Default::default(), cancel)
        .await
    {
        Ok(None) => {}
        Ok(Some(view)) => panic!("expected cancel, got status {}", view.status),
        Err(e) => panic!("expected cancel, got {}", e.code()),
    }
}

#[tokio::test]
async fn text_pages_are_capped_at_a_thousand_lines() {
    let _serial = SERIAL.lock().await;
    let lines: Vec<String> = (0..3000).map(|i| format!("line {i}")).collect();
    let body = lines.join("\n");
    let base = serve(vec![(
        Duration::ZERO,
        http_ok("text/plain", "", body.as_bytes()),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/lines"),
        RequestSettings::default(),
    )
    .await;
    send(&engine, "lines", id).await;

    let page = engine
        .response_text("lines", TextMode::Raw, 0, 5000)
        .await
        .unwrap();
    assert!(!page.lines.is_empty() && page.lines.len() <= 1000);
    assert_eq!(page.lines, lines[..page.lines.len()]);
    assert_eq!(page.total_lines, 3000);

    let next = engine
        .response_text("lines", TextMode::Raw, 1000, 10)
        .await
        .unwrap();
    assert_eq!(next.start, 1000);
    assert_eq!(next.lines, lines[1000..1010]);
}

#[tokio::test]
async fn a_long_line_of_invalid_utf8_still_pages_within_budget() {
    let _serial = SERIAL.lock().await;
    // Only continuation bytes: no character boundary to cut the line at.
    let body = vec![0x80u8; 3 * 1024 * 1024];
    let base = serve(vec![(
        Duration::ZERO,
        http_ok("application/octet-stream", "", &body),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/binary"),
        RequestSettings::default(),
    )
    .await;
    send(&engine, "binary", id).await;

    for mode in [TextMode::Raw, TextMode::Pretty] {
        let page = engine
            .response_text("binary", mode, 0, u32::MAX)
            .await
            .unwrap();
        let size = serde_json::to_vec(&page).unwrap().len();
        assert!(size <= MAX_PAYLOAD, "{mode:?} page of {size} bytes");
        assert!(page.total_lines > 1);
    }
}

#[tokio::test]
async fn bytes_are_clamped_to_one_mib() {
    let _serial = SERIAL.lock().await;
    let body = noise("bytes", 3 * 1024 * 1024);
    let base = serve(vec![(
        Duration::ZERO,
        http_ok("application/octet-stream", "", &body),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(
        dir.path(),
        &format!("{base}/bin"),
        RequestSettings::default(),
    )
    .await;
    send(&engine, "bin", id).await;

    let all = engine
        .response_bytes("bin", 0, 2 * 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(all, body[..1_048_576]);
    let mid = engine.response_bytes("bin", 1_000_000, 16).await.unwrap();
    assert_eq!(mid, body[1_000_000..1_000_016]);
}

#[tokio::test]
async fn save_writes_the_whole_body() {
    let _serial = SERIAL.lock().await;
    let body = noise("save", 64 * 1024);
    let base = serve(vec![(Duration::ZERO, http_ok("text/plain", "", &body))]);
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = open_one(dir.path(), &format!("{base}/save"), small_spill()).await;
    send(&engine, "save", id).await;

    let dest = dir.path().join("saved.txt");
    let written = engine.save_response_body("save", &dest).await.unwrap();
    assert_eq!(written, body.len() as u64);
    assert_eq!(fs::read(&dest).unwrap(), body);
}
