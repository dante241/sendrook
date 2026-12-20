//! Viewer budget for a 50 MB JSON response (run with `--release`): the first Pretty
//! page, index included, within `SENDROOK_PERF_BUDGET_MS` (default 3000 ms); the
//! next page within 50 ms. A debug build still pages but skips the timing checks
//! unless `SENDROOK_PERF_BUDGET_MS` is set: the budget is for release builds, and an
//! unoptimized pretty-print + index of 50 MB alone takes longer than 3 s.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, HistoryQuery, Id, Item, Request,
    RequestSettings, TextMode, Workspace,
};
use sendrook_storage::History;

const LEN: usize = 52_428_800;

/// A minified JSON array of objects, padded with whitespace to exactly `LEN` bytes.
fn big_json() -> Vec<u8> {
    let mut body = b"[".to_vec();
    let mut i = 0u64;
    loop {
        let item = format!(r#"{{"id":{i},"name":"item {i}","tags":["a","b"],"ok":true}}"#);
        if body.len() + item.len() + 2 > LEN {
            break;
        }
        if i > 0 {
            body.push(b',');
        }
        body.extend_from_slice(item.as_bytes());
        i += 1;
    }
    body.resize(LEN - 1, b' ');
    body.push(b']');
    body
}

fn serve(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut chunk = [0u8; 4096];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => head.extend_from_slice(&chunk[..n]),
            }
        }
        let header = format!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(&body);
    });
    base
}

/// `None` = skip the timing checks (debug build without `SENDROOK_PERF_BUDGET_MS`).
fn budget() -> Option<Duration> {
    match std::env::var("SENDROOK_PERF_BUDGET_MS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(ms) => Some(Duration::from_millis(ms)),
        None if cfg!(debug_assertions) => {
            eprintln!(
                "perf budget skipped: debug build (use --release or set SENDROOK_PERF_BUDGET_MS)"
            );
            None
        }
        None => Some(Duration::from_millis(3000)),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn fifty_mb_json_pages_within_budget() {
    let _serial = crate::serial_guard();
    pages_within_budget(
        Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap(),
        false,
    )
    .await;
}

/// Same budget while the send is also recorded into history (first 1 MiB kept).
#[tokio::test(flavor = "multi_thread")]
async fn fifty_mb_json_pages_within_budget_with_history() {
    let _serial = crate::serial_guard();
    let data = tempfile::tempdir().unwrap();
    let shared = EngineShared::new(SharedOptions {
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let ws = pages_within_budget(Engine::with_shared(shared), true).await;
    let history = History::open(&data.path().join("history.sqlite")).unwrap();
    let page = history
        .list(
            ws,
            &HistoryQuery {
                text: None,
                request_id: None,
                before: None,
                limit: 10,
            },
        )
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let entry = &page.entries[0];
    assert_eq!(entry.body_len, LEN as u64);
    assert!(entry.truncated);
    let body = history.body(entry.id).unwrap().unwrap();
    assert_eq!(body.bytes.len(), 1_048_576);
}

/// Sends the 50 MB response from a tab and pages it; with `history` it then waits for
/// the background history write. Returns the workspace id.
async fn pages_within_budget(engine: Engine, history: bool) -> Id {
    let base = serve(big_json());
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "big".into(),
        method: "GET".into(),
        url: format!("{base}/big"),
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
    };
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
            items: vec![Item::Request(req.clone())],
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(&ws, dir.path(), &mut index).unwrap();
    engine.open_workspace(dir.path()).await.unwrap();

    let view = engine
        .send_for_tab("perf", req.id, Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.body.len, LEN as u64);

    let started = Instant::now();
    let first = engine
        .response_text("perf", TextMode::Pretty, 0, 200)
        .await
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(first.lines.len(), 200);
    let budget = budget();
    if let Some(budget) = budget {
        assert!(elapsed < budget, "first page took {elapsed:?}");
    }

    let started = Instant::now();
    let next = engine
        .response_text("perf", TextMode::Pretty, 200, 200)
        .await
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(next.lines.len(), 200);
    if budget.is_some() {
        assert!(
            elapsed < Duration::from_millis(50),
            "next page took {elapsed:?}"
        );
    }
    engine.close_response("perf");
    if history {
        engine.history_idle().await;
    }
    ws.id
}
