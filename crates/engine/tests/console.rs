//! The request console: one redacted, bounded, in-memory entry per send, shared by
//! every engine of an `EngineShared`, with revision-based change notifications.
//! Local servers only (127.0.0.1:0), std threads.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, ExecutionResult, SharedOptions,
};
use sendrook_model::{
    ConsoleEntry, ConsoleFilter, ConsoleOutcome, Id, KeyValue, NewItem, ParentRef, RequestEdit,
    WorkspaceTemplate,
};
use tokio::sync::broadcast::error::TryRecvError;

const MASK: &str = "***";
const PREVIEW_MAX: usize = 16 * 1024;
const ENTRY_MAX: usize = 64 * 1024;
const MAX_BYTES: u64 = 8 * 1024 * 1024;

// ---------- local server ----------

struct Reply {
    status: u16,
    content_type: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    delay: Duration,
}

impl Reply {
    fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            content_type,
            headers: vec![],
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    fn header(mut self, k: &str, v: &str) -> Reply {
        self.headers.push((k.to_owned(), v.to_owned()));
        self
    }
}

const SECRET: &str = "abcQ7";

fn route(path: &str) -> Reply {
    let p = path.split('?').next().unwrap_or(path);
    match p {
        "/ok" => Reply::new(200, "application/json", r#"{"ok":true}"#),
        "/first" => Reply::new(200, "text/plain", "first body"),
        "/second" => Reply::new(200, "text/plain", "second body"),
        "/boom" => Reply::new(500, "text/plain", "server exploded"),
        "/echo" => Reply::new(
            200,
            "text/plain",
            format!("your token is {SECRET}, keep it"),
        ),
        "/cookie" => Reply::new(200, "text/plain", "c").header("Set-Cookie", "sid=zzz9; Path=/"),
        "/accented" => Reply::new(
            200,
            "text/plain; charset=utf-8",
            format!("x{}", "é".repeat(20_000)),
        ),
        "/png" => Reply::new(
            200,
            "image/png",
            vec![0x89, b'P', b'N', b'G', 0, 0, 0, 0, 1, 2, 3],
        ),
        "/large" => Reply::new(200, "text/plain", "z".repeat(11 * 1024 * 1024)),
        // ~240 KiB of headers: far over one entry's budget.
        "/fat" => (0..24).fold(Reply::new(200, "application/json", "{}"), |r, i| {
            r.header(&format!("X-Fat-{i}"), &"f".repeat(10 * 1024))
        }),
        // ~56 KiB of headers: under one entry's budget, 150+ of them exceed the total.
        "/wide" => (0..80).fold(Reply::new(200, "application/json", "{}"), |r, i| {
            r.header(&format!("X-Wide-{i:02}"), &"w".repeat(700))
        }),
        _ if p.starts_with("/slow") => Reply {
            delay: Duration::from_secs(2),
            ..Reply::new(200, "application/json", "{}")
        },
        _ => Reply::new(404, "text/plain", "nope"),
    }
}

/// Serves `route` on every connection (one thread each); returns the base URL.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            thread::spawn(move || {
                let head = read_head(&mut stream);
                let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
                let reply = route(&path);
                thread::sleep(reply.delay);
                let mut out = format!(
                    "HTTP/1.1 {} X\r\nConnection: close\r\nContent-Type: {}\r\nContent-Length: {}\r\n",
                    reply.status,
                    reply.content_type,
                    reply.body.len()
                );
                for (k, v) in &reply.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                let mut bytes = out.into_bytes();
                bytes.extend_from_slice(&reply.body);
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
            });
        }
    });
    base
}

/// The request head (the requests sent here have no body).
fn read_head(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// A local URL nothing listens on.
fn closed_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    base
}

// ---------- engine fixture ----------

struct Fx {
    e: Engine,
    dir: tempfile::TempDir,
    req: Id,
    base: String,
}

/// A workspace `name` with one request `R`, on `e`.
async fn workspace(e: &Engine, name: &str) -> (tempfile::TempDir, Id) {
    let dir = tempfile::tempdir().unwrap();
    e.create_workspace(dir.path(), name, WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (coll, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "C", None)
        .await
        .unwrap();
    let (req, _) = e
        .create_item(ParentRef::Collection(coll), NewItem::Request, "R", None)
        .await
        .unwrap();
    (dir, req)
}

async fn fx() -> Fx {
    let e = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let (dir, req) = workspace(&e, "Console").await;
    Fx {
        e,
        dir,
        req,
        base: serve(),
    }
}

fn all() -> ConsoleFilter {
    ConsoleFilter::default()
}

fn is_ulid(id: &Id) -> bool {
    let s = id.to_string();
    s.len() == 26
        && s.chars()
            .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
}

impl Fx {
    async fn set_url(&self, url: &str) {
        self.e
            .edit_request(self.req, RequestEdit::Url(url.to_owned()))
            .await
            .unwrap();
    }

    async fn set_headers(&self, headers: &[(&str, &str)]) {
        let rows = headers.iter().map(|(k, v)| KeyValue::new(*k, *v)).collect();
        self.e
            .edit_request(self.req, RequestEdit::Headers(rows))
            .await
            .unwrap();
    }

    /// Executes `path` on the local server.
    async fn send(&self, path: &str) -> Result<ExecutionResult, EngineError> {
        self.set_url(&format!("{}{path}", self.base)).await;
        self.e
            .execute(self.req, Default::default(), CancellationToken::new())
            .await
    }

    /// The newest entry, in full. `console_list` is newest-first; `started_unix_ms`
    /// ties within one millisecond and ULIDs are random within it, so neither orders.
    fn last(&self) -> ConsoleEntry {
        let snap = self.e.console_list(all());
        let newest = snap.entries.first().expect("an entry");
        self.e.console_get(newest.id).unwrap()
    }

    /// Starts sending the current request in the background; cancel with `token`.
    fn start(
        self: &Arc<Self>,
        token: CancellationToken,
    ) -> tokio::task::JoinHandle<Result<ExecutionResult, EngineError>> {
        let fx = self.clone();
        tokio::spawn(async move { fx.e.execute(fx.req, Default::default(), token).await })
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .collect()
}

async fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if let Some(v) = f() {
            return Some(v);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    None
}

// ---------------------------------------------------------------- AC-18

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_every_send_through_execute_or_a_tab_records_one_new_entry() {
    let f = fx().await;
    f.send("/ok").await.unwrap();
    f.send("/ok").await.unwrap();
    f.e.send_for_tab("tab-a", f.req, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    let snap = f.e.console_list(all());
    assert_eq!(snap.entries.len(), 3);
    let ids: BTreeSet<String> = snap.entries.iter().map(|e| e.id.to_string()).collect();
    assert_eq!(ids.len(), 3, "distinct ids");
    assert!(snap.entries.iter().all(|e| is_ulid(&e.id)));
    assert!(snap.entries.iter().all(|e| e.request_id == f.req));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_completed_entries_hold_the_redacted_wire_response_and_preview_even_for_500() {
    let f = fx().await;
    f.send("/boom").await.unwrap();
    let e = f.last();
    assert_eq!(e.outcome, ConsoleOutcome::Completed);
    assert_eq!(e.method, "GET");
    assert!(e.url.ends_with("/boom"), "{}", e.url);
    let sent = e.sent.as_ref().expect("sent request");
    assert_eq!(sent.method, "GET");
    assert!(sent.url.ends_with("/boom"));
    let response = e.response.as_ref().expect("response");
    assert_eq!(response.status, 500);
    assert!(!header(&response.headers, "content-type").is_empty());
    assert_eq!(response.size.body, "server exploded".len() as u64);
    assert!(response.timing.total > 0, "{:?}", response.timing);
    assert!(response.timing.total >= response.timing.ttfb);
    assert_eq!(response.body.text.as_deref(), Some("server exploded"));
    assert!(e.error.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_failures_before_the_wire_are_failed_with_the_engine_code_and_no_sent() {
    let f = fx().await;
    f.set_url(&format!("{}/x", closed_url())).await;
    let err =
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await
            .unwrap_err();
    let e = f.last();
    assert_eq!(e.outcome, ConsoleOutcome::Failed);
    let info = e.error.as_ref().expect("error");
    assert_eq!(info.code, err.code());
    assert!(info.code.starts_with("http."), "{}", info.code);
    assert!(e.sent.is_none());
    assert!(e.response.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_d_cancelled_entries_have_no_error() {
    let f = Arc::new(fx().await);
    f.set_url(&format!("{}/slow", f.base)).await;
    let token = CancellationToken::new();
    let task = f.start(token.clone());
    tokio::time::sleep(Duration::from_millis(300)).await;
    token.cancel();
    assert!(matches!(
        task.await.unwrap().unwrap(),
        ExecutionResult::Cancelled
    ));
    let e = f.last();
    assert_eq!(e.outcome, ConsoleOutcome::Cancelled);
    assert!(e.error.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_resolve_warnings_stay_on_failed_and_cancelled_entries() {
    let f = Arc::new(fx().await);
    let warned = |e: &ConsoleEntry| {
        e.warnings
            .iter()
            .any(|w| w.code == "request.path_param_empty")
    };
    f.set_url(&format!("{}/users/:id", closed_url())).await;
    let _ =
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await;
    let failed = f.last();
    assert_eq!(failed.outcome, ConsoleOutcome::Failed);
    assert!(warned(&failed), "{failed:?}");

    f.set_url(&format!("{}/slow/:id", f.base)).await;
    let token = CancellationToken::new();
    let task = f.start(token.clone());
    tokio::time::sleep(Duration::from_millis(300)).await;
    token.cancel();
    task.await.unwrap().unwrap();
    let cancelled = f.last();
    assert_eq!(cancelled.outcome, ConsoleOutcome::Cancelled);
    assert!(warned(&cancelled), "{cancelled:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_f_entries_outlive_closed_tabs_switched_workspaces_and_later_sends() {
    let f = fx().await;
    f.set_url(&format!("{}/first", f.base)).await;
    f.e.send_for_tab("t", f.req, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    let first = f.last();
    assert_eq!(
        first.response.as_ref().unwrap().body.text.as_deref(),
        Some("first body")
    );
    f.e.close_response("t");
    let (_other, _) = workspace(&f.e, "Other").await;
    assert_eq!(f.e.console_get(first.id).unwrap(), first);

    f.e.open_workspace(f.dir.path()).await.unwrap();
    f.set_url(&format!("{}/second", f.base)).await;
    f.e.send_for_tab("t", f.req, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(f.e.console_get(first.id).unwrap(), first);
    assert_eq!(f.e.console_list(all()).entries.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_g_script_logs_are_empty() {
    let f = fx().await;
    f.send("/ok").await.unwrap();
    assert!(f.last().script_logs.is_empty());
}

fn files_containing(dir: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    let Ok(read) = fs::read_dir(dir) else {
        return hits;
    };
    for e in read.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.contains("console") {
            hits.push(p.display().to_string());
        }
        if p.is_dir() {
            hits.extend(files_containing(&p, needle));
        } else if fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle)) {
            hits.push(p.display().to_string());
        }
    }
    hits
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_h_the_console_is_never_written_to_disk_and_a_new_engine_starts_empty() {
    let data = tempfile::tempdir().unwrap();
    let options = || SharedOptions {
        settings_path: Some(data.path().join("settings.json")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let base = serve();
    let e = Engine::with_shared(EngineShared::new(options()).unwrap());
    let (dir, req) = workspace(&e, "Disk").await;
    e.edit_request(
        req,
        RequestEdit::Url(format!("{base}/ok?marker=consolemarker42")),
    )
    .await
    .unwrap();
    e.execute(req, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    e.send_for_tab("t", req, Default::default(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(e.console_list(all()).entries.len(), 2);
    assert!(files_containing(data.path(), b"consolemarker42").is_empty());
    assert!(files_containing(&dir.path().join(".sendrook"), b"consolemarker42").is_empty());
    drop(e);

    let restarted = Engine::with_shared(EngineShared::new(options()).unwrap());
    assert!(restarted.console_list(all()).entries.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_i_entries_start_running_and_finish_exactly_once() {
    let f = Arc::new(fx().await);
    f.set_url(&format!("{}/slow", f.base)).await;
    let task = f.start(CancellationToken::new());
    let running = wait_for(|| {
        f.e.console_list(all())
            .entries
            .into_iter()
            .find(|e| e.outcome == ConsoleOutcome::Running)
    })
    .await
    .expect("a running entry while the send is in flight");
    assert_eq!(
        f.e.console_get(running.id).unwrap().outcome,
        ConsoleOutcome::Running
    );
    task.await.unwrap().unwrap();
    assert_eq!(
        f.e.console_get(running.id).unwrap().outcome,
        ConsoleOutcome::Completed
    );
    let revision = f.e.console_list(all()).revision;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let snap = f.e.console_list(all());
    assert_eq!(snap.revision, revision, "no later transition");
    assert_eq!(snap.entries.len(), 1);
    assert_eq!(snap.entries[0].outcome, ConsoleOutcome::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_j_engines_sharing_one_engine_shared_share_one_console() {
    let base = serve();
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let a = Engine::with_shared(shared.clone());
    let b = Engine::with_shared(shared);
    let (_da, ra) = workspace(&a, "Alpha").await;
    let (_db, rb) = workspace(&b, "Beta").await;
    for (e, r) in [(&a, ra), (&b, rb)] {
        e.edit_request(r, RequestEdit::Url(format!("{base}/ok")))
            .await
            .unwrap();
        e.execute(r, Default::default(), CancellationToken::new())
            .await
            .unwrap();
    }
    for e in [&a, &b] {
        let got: BTreeSet<(String, String)> = e
            .console_list(all())
            .entries
            .iter()
            .map(|x| (x.request_id.to_string(), x.workspace_name.clone()))
            .collect();
        assert_eq!(
            got,
            BTreeSet::from([
                (ra.to_string(), "Alpha".to_owned()),
                (rb.to_string(), "Beta".to_owned())
            ])
        );
    }
}

// ---------------------------------------------------------------- AC-19

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_credential_headers_are_masked_with_names_order_and_duplicates_kept() {
    let f = fx().await;
    f.set_headers(&[
        ("Authorization", "Bearer abc"),
        ("cookie", "s=1"),
        ("Set-Cookie", "t=2"),
        ("Proxy-Authorization", "Basic p"),
        ("X-API-Key", "k1"),
        ("API-Key", "k2"),
        ("x-api-key", "k3"),
        ("X-Plain", "visible"),
    ])
    .await;
    f.send("/cookie").await.unwrap();
    let e = f.last();
    assert!(e.redacted);
    let sent: Vec<(String, String)> = (e.sent.as_ref().unwrap().headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect();
    let sent = &sent;
    for name in [
        "authorization",
        "cookie",
        "set-cookie",
        "proxy-authorization",
        "x-api-key",
        "api-key",
    ] {
        let values = header(sent, name);
        assert!(!values.is_empty(), "{name} dropped instead of masked");
        assert!(values.iter().all(|v| *v == MASK), "{name}: {values:?}");
    }
    assert_eq!(header(sent, "x-api-key").len(), 2, "duplicates kept");
    assert_eq!(header(sent, "X-Plain"), vec!["visible"]);
    let names: Vec<&str> = sent.iter().map(|(k, _)| k.as_str()).collect();
    let pos = |n: &str| names.iter().position(|x| *x == n).unwrap();
    assert!(pos("Authorization") < pos("cookie"), "{names:?}");
    assert!(pos("cookie") < pos("Set-Cookie"), "{names:?}");
    assert!(pos("API-Key") < pos("x-api-key"), "{names:?}");
    assert!(pos("x-api-key") < pos("X-Plain"), "{names:?}");

    let received = &e.response.as_ref().unwrap().headers;
    let set_cookie = header(received, "set-cookie");
    assert_eq!(set_cookie, vec![MASK]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_url_credentials_are_dropped_and_secret_query_values_masked() {
    let f = fx().await;
    let with_user = f.base.replacen("http://", "http://u:p@", 1);
    let query = "token=abc&q=1&api_key=k&access_token=a&refresh_token=r&apikey=z&password=pw&client_secret=cs";
    f.set_url(&format!("{with_user}/x?{query}")).await;
    let _ =
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await;
    let e = f.last();
    let want = format!(
        "{}/x?token=***&q=1&api_key=***&access_token=***&refresh_token=***&apikey=***&password=***&client_secret=***",
        f.base
    );
    assert_eq!(e.url, want);
    if let Some(sent) = &e.sent {
        assert_eq!(sent.url, want);
    }
    assert!(e.redacted);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_known_secret_values_are_masked_in_previews_and_errors() {
    let f = fx().await;
    f.send(&format!("/echo?token={SECRET}")).await.unwrap();
    let preview = f.last().response.unwrap().body;
    let text = preview.text.unwrap();
    assert!(text.contains(MASK) && !text.contains(SECRET), "{text}");

    f.set_headers(&[("Authorization", &format!("Bearer {SECRET}"))])
        .await;
    f.set_url(&format!("{}/x?token={SECRET}", closed_url()))
        .await;
    let _ =
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await;
    let e = f.last();
    assert_eq!(e.outcome, ConsoleOutcome::Failed);
    let error = serde_json::to_string(&e.error).unwrap();
    assert!(!error.contains(SECRET), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_known_secret_values_are_masked_in_the_entry_and_sent_urls() {
    let f = fx().await;
    // Learned from a request header before the send; echoed in an unlisted param.
    f.set_headers(&[("X-API-Key", SECRET)]).await;
    f.send(&format!("/ok?key={SECRET}")).await.unwrap();
    // Learned only from the response's Set-Cookie, after the entry began.
    f.set_headers(&[]).await;
    f.send("/cookie?s=zzz9").await.unwrap();
    let ids: Vec<Id> =
        f.e.console_list(all())
            .entries
            .iter()
            .map(|s| s.id)
            .collect();
    assert_eq!(ids.len(), 2);
    for id in &ids {
        let e = f.e.console_get(*id).unwrap();
        let sent = e.sent.as_ref().expect("a sent request");
        assert!(e.redacted);
        let got = serde_json::to_string(&e).unwrap();
        for secret in [SECRET, "zzz9"] {
            assert!(!e.url.contains(secret), "{}", e.url);
            assert!(!sent.url.contains(secret), "{}", sent.url);
            assert!(!got.contains(secret), "{got}");
        }
    }
    let copied = f.e.console_copy(ids).unwrap();
    assert!(
        !copied.contains(SECRET) && !copied.contains("zzz9"),
        "{copied}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_previews_are_bounded_utf8_skip_binary_and_read_only_a_prefix_of_spills() {
    let f = fx().await;
    f.send("/accented").await.unwrap();
    let body = f.last().response.unwrap().body;
    let text = body.text.unwrap();
    assert!(text.len() <= PREVIEW_MAX && text.len() > PREVIEW_MAX - 4);
    assert!(text.starts_with('x') && text[1..].chars().all(|c| c == 'é'));
    assert!(body.truncated);
    assert_eq!(body.original_bytes, 1 + 20_000 * 2);

    f.send("/png").await.unwrap();
    let body = f.last().response.unwrap().body;
    assert!(body.omitted);
    assert!(body.text.is_none());

    // `execute` hands the spilled body to its caller: delete it.
    match f.send("/large").await.unwrap() {
        ExecutionResult::Completed { response, .. } => {
            if let sendrook_model::ResponseBody::File(path) = response.body {
                fs::remove_file(path).unwrap();
            }
        }
        ExecutionResult::Cancelled => panic!("cancelled"),
    }
    let body = f.last().response.unwrap().body;
    let text = body.text.unwrap();
    assert!(text.len() <= PREVIEW_MAX && text.len() > PREVIEW_MAX - 4);
    assert!(text.bytes().all(|b| b == b'z'));
    assert!(body.truncated);
    assert_eq!(body.original_bytes, 11 * 1024 * 1024);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_retention_keeps_the_newest_256_entries_and_evicts_the_oldest() {
    let f = fx().await;
    let mut first = None;
    for _ in 0..300 {
        f.send("/ok").await.unwrap();
        first.get_or_insert(f.last().id);
    }
    let snap = f.e.console_list(all());
    assert_eq!(snap.entries.len(), 256);
    assert_eq!(snap.evicted_count, 44);
    assert!(matches!(
        f.e.console_get(first.unwrap()),
        Err(EngineError::ConsoleMissing { .. })
    ));
    let newest = f.last().id;
    assert!(snap.entries.iter().any(|e| e.id == newest));
    // 256 ids is still within the copy limit.
    let ids: Vec<Id> = snap.entries.iter().map(|e| e.id).collect();
    let copied: Vec<ConsoleEntry> = serde_json::from_str(&f.e.console_copy(ids).unwrap()).unwrap();
    assert_eq!(copied.len(), 256);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_oversized_entries_are_cut_to_64_kib_and_marked_truncated() {
    let f = fx().await;
    // A 1 MiB request header (the transport caps response heads at 256 KiB).
    let big = "b".repeat(1024 * 1024);
    f.set_headers(&[("X-Big", &big)]).await;
    for _ in 0..20 {
        f.send("/fat").await.unwrap();
        let e = f.last();
        assert!(serde_json::to_vec(&e).unwrap().len() <= ENTRY_MAX);
        assert!(e.truncated);
    }
    let snap = f.e.console_list(all());
    assert!(snap.retained_bytes <= MAX_BYTES, "{}", snap.retained_bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_retained_bytes_stay_within_8_mib_by_evicting_the_oldest() {
    let f = fx().await;
    const SENDS: usize = 180;
    for _ in 0..SENDS {
        f.send("/wide").await.unwrap();
    }
    let snap = f.e.console_list(all());
    assert!(snap.retained_bytes <= MAX_BYTES, "{}", snap.retained_bytes);
    assert!(snap.retained_bytes > 0);
    assert!(snap.entries.len() < SENDS, "{}", snap.entries.len());
    assert_eq!(snap.evicted_count as usize + snap.entries.len(), SENDS);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_f_copy_returns_redacted_json_in_the_requested_order() {
    let f = fx().await;
    f.set_headers(&[("Authorization", "Bearer abc")]).await;
    f.send("/first").await.unwrap();
    let id1 = f.last().id;
    f.send("/second").await.unwrap();
    let id2 = f.last().id;
    let text = f.e.console_copy(vec![id2, id1]).unwrap();
    let copied: Vec<ConsoleEntry> = serde_json::from_str(&text).unwrap();
    assert_eq!(
        copied.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![id2, id1]
    );
    assert_eq!(copied[1], f.e.console_get(id1).unwrap());
    assert!(!text.contains("abc"), "{text}");
    let empty: serde_json::Value =
        serde_json::from_str(&f.e.console_copy(vec![]).unwrap()).unwrap();
    assert_eq!(empty, serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_g_copy_refuses_oversized_or_unknown_selections() {
    let f = fx().await;
    f.send("/ok").await.unwrap();
    let id = f.last().id;
    let err = f.e.console_copy(vec![id; 257]).unwrap_err();
    assert!(matches!(err, EngineError::ConsoleLimit { .. }), "{err:?}");
    assert_eq!(err.code(), "engine.console_limit");
    assert!(err.args().contains_key("limit"));

    let ghost = Id::new();
    let err = f.e.console_copy(vec![id, ghost]).unwrap_err();
    assert!(
        matches!(err, EngineError::ConsoleMissing { id } if id == ghost),
        "{err:?}"
    );
    assert_eq!(err.code(), "engine.console_missing");
    assert_eq!(err.args().get("id"), Some(&ghost.to_string()));

    for _ in 0..30 {
        f.send("/wide").await.unwrap();
    }
    let ids: Vec<Id> =
        f.e.console_list(all())
            .entries
            .iter()
            .map(|e| e.id)
            .collect();
    let err = f.e.console_copy(ids).unwrap_err();
    assert!(
        matches!(err, EngineError::ConsoleLimit { .. }),
        "over 1 MiB: {err:?}"
    );
}

/// Serialized size of entry `id`.
fn entry_len(f: &Fx, id: Id) -> usize {
    serde_json::to_vec(&f.e.console_get(id).unwrap())
        .unwrap()
        .len()
}

/// Sends `/ok` with an `X-Pad` header sized so the new entry serializes to exactly
/// `target` bytes (re-sending while timing digits shift the size); returns its id.
async fn entry_of_len(f: &Fx, target: usize) -> Id {
    let mut pad = target / 2;
    for _ in 0..20 {
        f.set_headers(&[("X-Pad", &"p".repeat(pad))]).await;
        f.send("/ok").await.unwrap();
        let id = f.last().id;
        let len = entry_len(f, id);
        if len == target {
            return id;
        }
        pad = (pad + target).checked_sub(len).expect("target too small");
    }
    panic!("no entry of {target} bytes");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_g_copy_accepts_exactly_1_mib_and_refuses_one_byte_more() {
    const COPY_MAX: usize = 1024 * 1024;
    let f = fx().await;
    let filler = entry_of_len(&f, 60_000).await;
    // `[`, `]`, `n` fillers, the last entry and a comma between each pair.
    let n = 17;
    let last_len = COPY_MAX - 2 - n * 60_000 - n;
    assert!(last_len < ENTRY_MAX, "{last_len}");

    let mut ids = vec![filler; n];
    ids.push(entry_of_len(&f, last_len).await);
    let text = f.e.console_copy(ids.clone()).unwrap();
    assert_eq!(text.len(), COPY_MAX);

    *ids.last_mut().unwrap() = entry_of_len(&f, last_len + 1).await;
    let err = f.e.console_copy(ids).unwrap_err();
    assert!(matches!(err, EngineError::ConsoleLimit { .. }), "{err:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_h_failed_entries_never_expose_the_authorization_value() {
    let f = fx().await;
    f.set_headers(&[("Authorization", "Bearer abc")]).await;
    f.set_url(&format!("{}/x", closed_url())).await;
    let _ =
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await;
    let e = f.last();
    assert_eq!(e.outcome, ConsoleOutcome::Failed);
    let json = serde_json::to_string(&f.e.console_get(e.id).unwrap()).unwrap();
    assert!(!json.contains("abc"), "{json}");
    let detail = format!("{:?}", e.error.as_ref().unwrap().detail);
    assert!(!detail.contains("abc"), "{detail}");
    let debug = format!("{e:?}");
    assert!(!debug.contains("abc"), "{debug}");
}

// ---------------------------------------------------------------- AC-20

/// Every revision received so far, in order (lag reported as `None`).
fn drain(
    rx: &mut tokio::sync::broadcast::Receiver<sendrook_model::ConsoleChanged>,
) -> Vec<Option<u64>> {
    let mut out = vec![];
    loop {
        match rx.try_recv() {
            Ok(c) => out.push(Some(c.revision)),
            Err(TryRecvError::Lagged(_)) => out.push(None),
            Err(_) => return out,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_every_change_bumps_the_revision_and_is_broadcast() {
    let f = fx().await;
    let mut rx = f.e.subscribe_console();
    let r0 = f.e.console_list(all()).revision;

    f.send("/ok").await.unwrap(); // add + finish
    let after_send = f.e.console_list(all()).revision;
    assert!(after_send >= r0 + 2, "{r0} -> {after_send}");
    let got: Vec<u64> = drain(&mut rx).into_iter().flatten().collect();
    assert!(got.windows(2).all(|w| w[0] < w[1]), "{got:?}");
    assert_eq!(got.last(), Some(&after_send));

    f.e.console_clear();
    let after_clear = f.e.console_list(all()).revision;
    assert!(after_clear > after_send);
    assert_eq!(drain(&mut rx).last(), Some(&Some(after_clear)));

    // An add that evicts the oldest entry is still announced.
    for _ in 0..256 {
        f.send("/ok").await.unwrap();
    }
    drain(&mut rx);
    let before = f.e.console_list(all()).revision;
    f.send("/ok").await.unwrap();
    let snap = f.e.console_list(all());
    assert_eq!(snap.evicted_count, 1);
    assert!(snap.revision > before);
    let got: Vec<u64> = drain(&mut rx).into_iter().flatten().collect();
    assert_eq!(got.last(), Some(&snap.revision));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_list_reports_the_current_revision_with_its_entries() {
    let f = fx().await;
    let mut rx = f.e.subscribe_console();
    f.send("/ok").await.unwrap();
    let last = drain(&mut rx).into_iter().flatten().last().unwrap();
    let snap = f.e.console_list(all());
    assert_eq!(snap.revision, last);
    assert_eq!(snap.entries.len(), 1);
    // A change after the snapshot carries a larger revision.
    f.send("/ok").await.unwrap();
    let next = drain(&mut rx).into_iter().flatten().collect::<Vec<_>>();
    assert!(!next.is_empty() && next.iter().all(|r| *r > snap.revision));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_clear_empties_the_console_and_late_finishers_stay_out() {
    let f = Arc::new(fx().await);
    f.send("/ok").await.unwrap();
    let before = f.e.console_list(all()).revision;
    f.e.console_clear();
    let snap = f.e.console_list(all());
    assert!(snap.entries.is_empty());
    assert!(snap.revision > before);

    f.set_url(&format!("{}/slow", f.base)).await;
    let task = f.start(CancellationToken::new());
    let running = wait_for(|| f.e.console_list(all()).entries.first().map(|e| e.id))
        .await
        .expect("running entry");
    f.e.console_clear();
    task.await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(f.e.console_list(all()).entries.is_empty());
    assert!(matches!(
        f.e.console_get(running),
        Err(EngineError::ConsoleMissing { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_a_lagging_receiver_gets_one_invalidation_with_the_current_revision() {
    let f = fx().await;
    let mut rx = f.e.subscribe_console();
    for _ in 0..1000 {
        f.e.console_clear();
    }
    let current = f.e.console_list(all()).revision;
    assert_eq!(drain(&mut rx), vec![None, Some(current)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_e_get_after_clear_is_console_missing() {
    let f = fx().await;
    f.send("/ok").await.unwrap();
    let id = f.last().id;
    f.e.console_clear();
    let err = f.e.console_get(id).unwrap_err();
    assert!(
        matches!(err, EngineError::ConsoleMissing { id: x } if x == id),
        "{err:?}"
    );
    assert_eq!(err.code(), "engine.console_missing");
}

// ---------------------------------------------------------------- AC-18.k

/// AC-18.k (release only: `cargo test --release -p sendrook-engine --test it --
/// --ignored console::ac18_k_perf`): recording a send adds ≤ 0.5 ms median to `execute` on localhost.
/// The console cannot be switched off, so this bounds it from above: everything
/// `execute` spends outside the HTTP exchange (`timing.total`: DNS → last body byte),
/// console begin + finish included, must have a median ≤ 0.5 ms.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "perf: run in release"]
async fn ac18_k_perf_console_recording_adds_at_most_half_a_millisecond_median() {
    let f = fx().await;
    // Credentials and a secret query value, so the redaction path runs every time.
    f.set_headers(&[("Authorization", "Bearer abc"), ("Cookie", "s=1")])
        .await;
    f.set_url(&format!("{}/echo?token=abc&q=1", f.base)).await;
    for _ in 0..20 {
        f.e.execute(f.req, Default::default(), CancellationToken::new())
            .await
            .unwrap();
    }
    let mut outside_http_us = vec![0u64; 300];
    for slot in &mut outside_http_us {
        let start = Instant::now();
        let r =
            f.e.execute(f.req, Default::default(), CancellationToken::new())
                .await
                .unwrap();
        let wall = start.elapsed().as_micros() as u64;
        let ExecutionResult::Completed { response, .. } = r else {
            panic!("cancelled")
        };
        *slot = wall.saturating_sub(response.timing.total);
    }
    outside_http_us.sort_unstable();
    let median = outside_http_us[outside_http_us.len() / 2];
    println!("execute outside HTTP (console included): median {median} µs");
    assert!(
        median <= 500,
        "median {median} µs > 500 µs (p90 {} µs)",
        outside_http_us[outside_http_us.len() * 9 / 10]
    );
    assert_eq!(f.e.console_list(all()).entries.len(), 256);
}
