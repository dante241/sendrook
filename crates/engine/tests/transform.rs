//! Filter (JSONPath in process, jq in the worker process) and line diff of response
//! snapshots into paged documents (AC-06, AC-07, AC-08, AC-11.d). Local servers only
//! (127.0.0.1:0); worker processes are counted with `ps` (macOS/Linux).
#![allow(clippy::disallowed_methods)]
#![allow(
    clippy::await_holding_lock,
    reason = "worker_lock serialises tests that count worker processes"
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard};
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    DiffKind, DiffPart, DiffRow, FilterLanguage, FilterSpec, Id, NewItem, ParentRef, RequestEdit,
    ResponseRef, TransformView, WorkspaceTemplate,
};

const PAGE_BYTES: usize = 256 * 1024;
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0xff, 0xfe,
];

// ---------- local server ----------

/// `n` numbered lines, line `changed` (if any) altered.
fn numbered(n: usize, changed: Option<usize>) -> String {
    (0..n)
        .map(|i| {
            if Some(i) == changed {
                format!("line {i} changed\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect()
}

fn many_items(n: usize) -> String {
    let items: Vec<String> = (0..n)
        .map(|i| format!("{{\"id\":{i},\"name\":\"item {i}\",\"tags\":[\"a\",\"b\"]}}"))
        .collect();
    format!("{{\"items\":[{}]}}", items.join(","))
}

/// Minified JSON on one line longer than a display line, then `end⏎`; `changed`
/// alters one byte in the middle of the JSON.
fn minified(changed: bool) -> String {
    let json = many_items(200);
    let json = if changed {
        json.replacen("\"item 100\"", "\"item 10x\"", 1)
    } else {
        json
    };
    format!("{json}\nend\n")
}

/// `n` lines that share nothing between `seed`s.
fn distinct_lines(seed: &str, n: usize) -> String {
    (0..n).map(|i| format!("{seed} {i} {seed}\n")).collect()
}

/// `n` lines, each `a` or `b` by a fixed pseudo-random `seed`: two such bodies share
/// many lines in scattered places, the costly case for a line diff.
fn coin_lines(seed: u64, n: usize) -> String {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            if x >> 63 == 0 { "a\n" } else { "b\n" }
        })
        .collect()
}

fn route(path: &str) -> (&'static str, Vec<u8>) {
    let json = |s: &str| ("application/json", s.as_bytes().to_vec());
    let text = |s: &str| ("text/plain", s.as_bytes().to_vec());
    match path {
        "/items" => json(r#"{"items":[{"id":1},{"id":2}]}"#),
        "/big-int" => json(r#"{"n":12345678901234567890}"#),
        "/min-int" => json(r#"{"n":-9223372036854775808}"#),
        "/abc" => json("abc"),
        "/ax" => json(r#"{"a":"x"}"#),
        "/png" => ("image/png", PNG.to_vec()),
        "/many" => json(&many_items(3000)),
        "/medium" => json(&many_items(60_000)),
        "/long-string" => json(&format!("{{\"s\":\"{}\"}}", "x".repeat(1024 * 1024))),
        "/long-line" => text(&"y".repeat(1024 * 1024)),
        "/long-line-changed" => text(&format!("{}z", "y".repeat(1024 * 1024))),
        "/minified" => json(&minified(false)),
        "/minified-changed" => json(&minified(true)),
        "/abc-lines" => text("a\nb\nc\n"),
        "/abc-upper" => text("a\nB\nc\n"),
        "/crlf" => text("a\r\nb\r\n"),
        "/lf" => text("a\nb\n"),
        "/ac-lines" => text("a\nc\n"),
        "/no-final-newline" => text("a\nb"),
        "/rows" => text(&numbered(3000, None)),
        "/rows-changed" => text(&numbered(3000, Some(1500))),
        "/distinct-a" => text(&distinct_lines("left", 20_000)),
        "/distinct-b" => text(&distinct_lines("right", 20_000)),
        "/coin-a" => text(&coin_lines(1, 400_000)),
        "/coin-b" => text(&coin_lines(2, 400_000)),
        _ => ("text/plain", b"nope".to_vec()),
    }
}

/// Serves `route` on every connection until the test process exits.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            thread::spawn(move || answer(stream));
        }
    });
    base
}

fn answer(mut stream: TcpStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut head = Vec::new();
    let mut chunk = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let (mime, body) = route(&path);
    let header = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

// ---------- engine ----------

fn worker_exe() -> PathBuf {
    env!("CARGO_BIN_EXE_sendrook-transform-worker").into()
}

struct Ctx {
    engine: Arc<Engine>,
    request: Id,
    base: String,
    _dir: tempfile::TempDir,
}

async fn ctx_with(deadline: Duration, worker: PathBuf) -> Ctx {
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            transform_worker: Some(worker),
            transform_deadline: deadline,
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    engine
        .create_workspace(dir.path(), "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (coll, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "C", None)
        .await
        .unwrap();
    let (request, _) = engine
        .create_item(ParentRef::Collection(coll), NewItem::Request, "R", None)
        .await
        .unwrap();
    Ctx {
        engine: Arc::new(engine),
        request,
        base: serve(),
        _dir: dir,
    }
}

async fn ctx() -> Ctx {
    ctx_with(Duration::from_secs(60), worker_exe()).await
}

fn snap(id: Id) -> ResponseRef {
    ResponseRef::Snapshot { id }
}

fn spec(language: FilterLanguage, expression: &str) -> FilterSpec {
    FilterSpec {
        language,
        expression: expression.into(),
    }
}

fn err<T: std::fmt::Debug>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(v) => panic!("expected an error, got {v:?}"),
        Err(e) => e,
    }
}

impl Ctx {
    fn e(&self) -> &Engine {
        &self.engine
    }

    /// Sends `path` in `tab`; returns (current, previous) snapshot ids.
    async fn send_in(&self, tab: &str, path: &str) -> (Id, Option<Id>) {
        self.e()
            .edit_request(
                self.request,
                RequestEdit::Url(format!("{}{path}", self.base)),
            )
            .await
            .unwrap();
        let view = self
            .e()
            .send_for_tab(
                tab,
                self.request,
                Default::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("completed");
        (view.snapshot_id, view.previous_snapshot_id)
    }

    /// Sends `path` in a fresh tab; returns its snapshot id.
    async fn snapshot(&self, path: &str) -> Id {
        self.send_in(&Id::new().to_string(), path).await.0
    }

    /// Sends `old` then `new` in one tab; returns (current, baseline) snapshot ids.
    async fn pair(&self, old: &str, new: &str) -> (Id, Id) {
        let tab = Id::new().to_string();
        self.send_in(&tab, old).await;
        let (cur, prev) = self.send_in(&tab, new).await;
        (cur, prev.expect("previous"))
    }

    async fn filter(
        &self,
        snapshot: Id,
        language: FilterLanguage,
        expr: &str,
    ) -> Result<TransformView, EngineError> {
        self.e()
            .response_filter(Id::new(), snap(snapshot), spec(language, expr))
            .await
            .map(|v| v.expect("not cancelled"))
    }

    async fn doc(&self, snapshot: Id, language: FilterLanguage, expr: &str) -> TransformView {
        self.filter(snapshot, language, expr)
            .await
            .unwrap_or_else(|e| panic!("{expr}: {} {e}", e.code()))
    }

    /// Every line of a filter document, read page by page (each page checked bounded).
    async fn text(&self, doc: Id) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let page = self
                .e()
                .response_filter_text(doc, lines.len() as u64, 1000)
                .await
                .unwrap();
            assert!(page.lines.len() <= 1000);
            assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
            let done = page.lines.is_empty();
            lines.extend(page.lines);
            if done || lines.len() as u64 >= page.total_lines {
                return lines;
            }
        }
    }

    async fn diff(&self, current: Id, baseline: Id) -> Result<TransformView, EngineError> {
        self.e()
            .response_diff(Id::new(), snap(current), snap(baseline), DiffPart::Body)
            .await
            .map(|v| v.expect("not cancelled"))
    }

    /// Every row of a diff document, read page by page (each page checked bounded).
    async fn rows(&self, doc: Id) -> Vec<DiffRow> {
        let mut rows = Vec::new();
        loop {
            let page = self
                .e()
                .response_diff_page(doc, rows.len() as u64, 1000)
                .await
                .unwrap();
            assert!(page.rows.len() <= 1000);
            assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
            let done = page.rows.is_empty();
            rows.extend(page.rows);
            if done || rows.len() as u64 >= page.total_rows {
                return rows;
            }
        }
    }

    async fn diff_rows(&self, old: &str, new: &str) -> Vec<DiffRow> {
        let (cur, prev) = self.pair(old, new).await;
        let view = self.diff(cur, prev).await.unwrap();
        self.rows(view.id).await
    }
}

fn count(rows: &[DiffRow], kind: DiffKind) -> usize {
    rows.iter().filter(|r| r.kind == kind).count()
}

// ---------- worker processes ----------

/// Tests that count worker processes run one at a time, and start only once the
/// previous holder's worker has exited (a finished or failed jq returns before its
/// child is reaped, so a leftover would be counted as the next test's worker).
fn worker_lock() -> MutexGuard<'static, ()> {
    let guard = crate::serial_guard();
    #[cfg(unix)]
    assert!(
        wait_for(Duration::from_secs(10), || worker_children() == 0),
        "a previous test left a worker running"
    );
    guard
}

/// Processes whose parent is this test process and whose command line holds
/// `--sendrook-transform-worker`.
///
/// `ps` writes to a temporary file, not a pipe: on macOS std creates pipes with
/// `pipe()` + a separate `FD_CLOEXEC`, so a jq worker the engine spawns at that moment
/// can inherit the write end of `ps`'s stdout pipe; reading it to EOF then blocks until
/// that worker exits (an endless filter: the 60 s job deadline of `ctx()`), and the
/// count it returns is 60 s stale. That was the ac07 c/e/h flake under load.
#[cfg(unix)]
fn worker_children() -> usize {
    let mut file = tempfile::tempfile().unwrap();
    let status = std::process::Command::new("ps")
        .args(["-A", "-o", "ppid=,pid=,command="])
        .stdout(file.try_clone().unwrap())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "ps: {status}");
    let mut out = String::new();
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0)).unwrap();
    file.read_to_string(&mut out).unwrap();
    let me = std::process::id().to_string();
    out.lines()
        .filter(|l| {
            let mut parts = l.split_whitespace();
            parts.next() == Some(me.as_str()) && l.contains("--sendrook-transform-worker")
        })
        .count()
}

#[cfg(unix)]
fn wait_for(limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + limit;
    while std::time::Instant::now() < end {
        if f() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    f()
}

// ---------- AC-06 JSONPath ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_json_path_produces_one_json_array() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let doc = c.doc(s, FilterLanguage::JsonPath, "$.items[*].id").await;
    let page = c.e().response_filter_text(doc.id, 0, 1000).await.unwrap();
    let value: serde_json::Value = serde_json::from_str(&page.lines.join("\n")).unwrap();
    assert_eq!(value, serde_json::json!([1, 2]));
    assert_eq!(page.total_lines, doc.total_lines);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_json_path_without_match_is_empty_array() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let doc = c.doc(s, FilterLanguage::JsonPath, "$.nope").await;
    let value: serde_json::Value = serde_json::from_str(&c.text(doc.id).await.join("\n")).unwrap();
    assert_eq!(value, serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_json_path_keeps_every_digit_of_64_bit_integers() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    for (path, digits) in [
        ("/big-int", "12345678901234567890"),
        ("/min-int", "-9223372036854775808"),
    ] {
        let s = c.snapshot(path).await;
        let doc = c.doc(s, FilterLanguage::JsonPath, "$.n").await;
        let text = c.text(doc.id).await.join("\n");
        assert!(text.contains(digits), "{path}: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_malformed_json_path_is_invalid_filter() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let e = err(c.filter(s, FilterLanguage::JsonPath, "$.items[").await);
    assert_eq!(e.code(), "response.invalid_filter");
    assert_eq!(
        e.args().get("language").map(String::as_str),
        Some("json_path")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_non_json_and_binary_bodies_report_why() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/abc").await;
    let e = err(c.filter(s, FilterLanguage::JsonPath, "$").await);
    assert_eq!(e.code(), "response.invalid_json");
    let args = e.args();
    assert!(
        args.contains_key("line") && args.contains_key("column"),
        "{args:?}"
    );

    let s = c.snapshot("/png").await;
    let e = err(c.filter(s, FilterLanguage::JsonPath, "$").await);
    assert_eq!(e.code(), "response.unsupported_body");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_filter_pages_are_bounded_and_closed_document_is_missing() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/many").await;
    let doc = c.doc(s, FilterLanguage::JsonPath, "$.items[*]").await;
    assert!(doc.total_lines > 1000);
    let page = c.e().response_filter_text(doc.id, 0, 5000).await.unwrap();
    assert!(page.lines.len() <= 1000);
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    let lines = c.text(doc.id).await;
    assert_eq!(lines.len() as u64, doc.total_lines);
    let value: serde_json::Value = serde_json::from_str(&lines.join("\n")).unwrap();
    assert_eq!(value.as_array().unwrap().len(), 3000);

    c.e().response_document_close(doc.id).await.unwrap();
    let e = err(c.e().response_filter_text(doc.id, 0, 10).await);
    assert_eq!(e.code(), "response.document_missing");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac06_g_json_path_runs_in_the_engine_process() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/medium").await;
    let engine = c.engine.clone();
    let job = tokio::spawn(async move {
        engine
            .response_filter(
                Id::new(),
                snap(s),
                spec(FilterLanguage::JsonPath, "$.items[*].name"),
            )
            .await
    });
    let mut seen = 0;
    while !job.is_finished() {
        seen = seen.max(worker_children());
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(job.await.unwrap().unwrap().is_some());
    assert_eq!(seen.max(worker_children()), 0, "JSONPath spawned a process");
}

// ---------- AC-07 jq ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_jq_writes_one_compact_line_per_output() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let doc = c.doc(s, FilterLanguage::Jq, ".items[] | .id").await;
    assert_eq!(doc.total_lines, 2);
    assert_eq!(c.text(doc.id).await, vec!["1", "2"]);

    let doc = c.doc(s, FilterLanguage::Jq, ".items").await;
    assert_eq!(c.text(doc.id).await, vec![r#"[{"id":1},{"id":2}]"#]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_jq_without_outputs_is_an_empty_document() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    for expr in ["empty", ".items[] | select(.id > 9)"] {
        let doc = c.doc(s, FilterLanguage::Jq, expr).await;
        assert_eq!(doc.total_lines, 0, "{expr}");
        assert!(c.text(doc.id).await.is_empty(), "{expr}");
    }
}

#[cfg(unix)]
const ENDLESS: &str = "reduce range(1e13) as $x (0; .)";

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_jq_runs_in_one_worker_process_gone_when_done() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let doc = c.doc(s, FilterLanguage::Jq, ".items | length").await;
    assert_eq!(c.text(doc.id).await, vec!["2"]);
    assert_eq!(worker_children(), 0, "a finished jq leaves no worker");

    let job = Id::new();
    let engine = c.engine.clone();
    let running = tokio::spawn(async move {
        engine
            .response_filter(job, snap(s), spec(FilterLanguage::Jq, ENDLESS))
            .await
    });
    let seen = tokio::task::spawn_blocking(|| {
        wait_for(Duration::from_secs(10), || worker_children() == 1)
    })
    .await
    .unwrap();
    assert!(seen, "exactly one worker while jq runs");
    assert_eq!(worker_children(), 1);
    assert!(c.e().cancel_transform(job));
    let _ = running.await.unwrap();
    let gone =
        tokio::task::spawn_blocking(|| wait_for(Duration::from_secs(5), || worker_children() == 0))
            .await
            .unwrap();
    assert!(gone, "worker gone after the job");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_jq_past_deadline_times_out_and_worker_is_reaped() {
    let _lock = worker_lock();
    let c = ctx_with(Duration::from_secs(1), worker_exe()).await;
    let s = c.snapshot("/items").await;
    let e = err(c.filter(s, FilterLanguage::Jq, "def f: f; f").await);
    assert_eq!(e.code(), "transform.timeout");
    let gone =
        tokio::task::spawn_blocking(|| wait_for(Duration::from_secs(5), || worker_children() == 0))
            .await
            .unwrap();
    assert!(gone, "worker killed and reaped after the deadline");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_cancel_returns_none_and_kills_the_worker() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let job = Id::new();
    let engine = c.engine.clone();
    let running = tokio::spawn(async move {
        engine
            .response_filter(job, snap(s), spec(FilterLanguage::Jq, ENDLESS))
            .await
    });
    let seen = tokio::task::spawn_blocking(|| {
        wait_for(Duration::from_secs(10), || worker_children() == 1)
    })
    .await
    .unwrap();
    assert!(seen, "worker running");
    assert!(c.e().cancel_transform(job));
    let result = running.await.unwrap();
    assert!(matches!(result, Ok(None)), "{result:?}");
    let gone =
        tokio::task::spawn_blocking(|| wait_for(Duration::from_secs(5), || worker_children() == 0))
            .await
            .unwrap();
    assert!(gone, "worker killed after cancel");
    assert!(!c.e().cancel_transform(job), "the job is over");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_jq_cannot_read_input_environment_or_modules() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    for expr in ["input", "$ENV", "env", "import \"x\" as y; ."] {
        let e = err(c.filter(s, FilterLanguage::Jq, expr).await);
        assert_eq!(e.code(), "response.invalid_filter", "{expr}: {e}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_jq_syntax_and_runtime_errors_differ() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let e = err(c.filter(s, FilterLanguage::Jq, ".[").await);
    assert_eq!(e.code(), "response.invalid_filter");
    assert_eq!(e.args().get("language").map(String::as_str), Some("jq"));

    let s = c.snapshot("/ax").await;
    let e = err(c.filter(s, FilterLanguage::Jq, ".a + 1").await);
    assert_eq!(e.code(), "response.filter_runtime");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_reusing_a_running_job_id_is_refused() {
    let _lock = worker_lock();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let job = Id::new();
    let engine = c.engine.clone();
    let running = tokio::spawn(async move {
        engine
            .response_filter(job, snap(s), spec(FilterLanguage::Jq, ENDLESS))
            .await
    });
    let seen = tokio::task::spawn_blocking(|| {
        wait_for(Duration::from_secs(10), || worker_children() == 1)
    })
    .await
    .unwrap();
    assert!(seen, "worker running");
    let e = err(c
        .e()
        .response_filter(job, snap(s), spec(FilterLanguage::Jq, "."))
        .await);
    assert_eq!(e.code(), "response.job_exists");
    let e = err(c
        .e()
        .response_diff(job, snap(s), snap(s), DiffPart::Body)
        .await);
    assert_eq!(e.code(), "response.job_exists");
    assert!(c.e().cancel_transform(job));
    let _ = running.await.unwrap();
    // `response_filter` returns on cancel before the worker is reaped; leave none behind
    // for the next worker-counting test (it would satisfy its `worker_children() == 1`).
    let gone =
        tokio::task::spawn_blocking(|| wait_for(Duration::from_secs(5), || worker_children() == 0))
            .await
            .unwrap();
    assert!(gone, "worker gone after cancel");
}

/// Workers spawned at the same time as another job's pipes are created (an endless one
/// alongside quick ones) do not keep that job's output open: every quick job finishes
/// well within its deadline while the endless workers still run.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_concurrent_endless_job_does_not_hold_another_jobs_output() {
    let _lock = worker_lock();
    let deadline = Duration::from_secs(5);
    let slow = ctx().await;
    let quick = ctx_with(deadline, worker_exe()).await;
    let slow_source = slow.snapshot("/items").await;
    let quick_source = quick.snapshot("/items").await;
    for round in 0..25 {
        let endless: Vec<_> = (0..2)
            .map(|_| {
                let (engine, job) = (slow.engine.clone(), Id::new());
                let run = tokio::spawn(async move {
                    engine
                        .response_filter(job, snap(slow_source), spec(FilterLanguage::Jq, ENDLESS))
                        .await
                });
                (job, run)
            })
            .collect();
        let quick_jobs: Vec<_> = (0..4)
            .map(|_| {
                let engine = quick.engine.clone();
                tokio::spawn(async move {
                    let start = std::time::Instant::now();
                    let r = engine
                        .response_filter(
                            Id::new(),
                            snap(quick_source),
                            spec(FilterLanguage::Jq, "."),
                        )
                        .await;
                    (r, start.elapsed())
                })
            })
            .collect();
        for run in quick_jobs {
            let finished = tokio::time::timeout(deadline + Duration::from_secs(2), run).await;
            let Ok(Ok((result, took))) = finished else {
                panic!("round {round}: a quick job is held past its deadline");
            };
            assert!(matches!(result, Ok(Some(_))), "round {round}: {result:?}");
            assert!(took < deadline, "round {round}: took {took:?}");
        }
        for (job, run) in endless {
            while !slow.e().cancel_transform(job) && !run.is_finished() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let _ = run.await.unwrap();
        }
    }
    let gone =
        tokio::task::spawn_blocking(|| wait_for(Duration::from_secs(5), || worker_children() == 0))
            .await
            .unwrap();
    assert!(gone, "workers gone after cancel");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn contract_worker_dying_abnormally_is_engine_internal() {
    let _lock = worker_lock();
    let c = ctx_with(Duration::from_secs(10), "/usr/bin/false".into()).await;
    let s = c.snapshot("/items").await;
    let e = err(c.filter(s, FilterLanguage::Jq, ".").await);
    assert_eq!(e.code(), "engine.internal");
}

// ---------- AC-08 diff ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_line_diff_numbers_both_sides() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let rows = c.diff_rows("/abc-lines", "/abc-upper").await;
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.kind, r.old_line, r.new_line, r.text.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (DiffKind::Equal, Some(1), Some(1), "a"),
            (DiffKind::Delete, Some(2), None, "b"),
            (DiffKind::Insert, None, Some(2), "B"),
            (DiffKind::Equal, Some(3), Some(3), "c"),
        ]
    );
}

/// Rows are logical lines of the raw body: a 1-byte change inside a minified JSON line
/// longer than a display line is one delete and one insert, numbered by line, each
/// ending in a newline.
#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_long_line_changed_by_one_byte_is_one_delete_and_one_insert() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (old, new) = (minified(false), minified(true));
    assert!(old.find('\n').unwrap() > 4096, "the JSON line is long");
    let rows = c.diff_rows("/minified", "/minified-changed").await;
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.kind, r.old_line, r.new_line, r.newline, r.text.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                DiffKind::Delete,
                Some(1),
                None,
                true,
                old.lines().next().unwrap()
            ),
            (
                DiffKind::Insert,
                None,
                Some(1),
                true,
                new.lines().next().unwrap()
            ),
            (DiffKind::Equal, Some(2), Some(2), true, "end"),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_identical_bodies_are_all_equal() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let rows = c.diff_rows("/abc-lines", "/abc-lines").await;
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.kind == DiffKind::Equal), "{rows:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_crlf_is_not_normalised_and_missing_final_newline_shows() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let rows = c.diff_rows("/crlf", "/lf").await;
    assert!(
        count(&rows, DiffKind::Insert) + count(&rows, DiffKind::Delete) > 0,
        "CRLF is not normalised: {rows:?}"
    );

    let rows = c.diff_rows("/lf", "/no-final-newline").await;
    assert!(!rows.last().unwrap().newline, "{rows:?}");
}

/// AC-08.h: the baseline can be a saved example; its body is the old side.
#[tokio::test(flavor = "multi_thread")]
async fn ac08_h_example_baseline_diffs_the_example_body_against_the_snapshot() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    // Given an example saved from a response `a⏎b⏎c⏎`
    let old = c.snapshot("/abc-lines").await;
    let example = c
        .e()
        .example_save(c.request, snap(old), "Base".into(), false)
        .await
        .unwrap()
        .summary
        .id;
    // and a current snapshot `a⏎B⏎c⏎`
    let current = c.snapshot("/abc-upper").await;
    // When diffing the current snapshot against the example
    let view = c
        .e()
        .response_diff(
            Id::new(),
            snap(current),
            ResponseRef::Example { id: example },
            DiffPart::Body,
        )
        .await
        .unwrap()
        .expect("not cancelled");
    // Then the example body is the old side, the snapshot the new side
    let got: Vec<_> = c
        .rows(view.id)
        .await
        .iter()
        .map(|r| (r.kind, r.old_line, r.new_line, r.text.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            (DiffKind::Equal, Some(1), Some(1), "a".to_owned()),
            (DiffKind::Delete, Some(2), None, "b".to_owned()),
            (DiffKind::Insert, None, Some(2), "B".to_owned()),
            (DiffKind::Equal, Some(3), Some(3), "c".to_owned()),
        ]
    );
    // and an unknown example id is an error, not an empty diff
    let ghost = c
        .e()
        .response_diff(
            Id::new(),
            snap(current),
            ResponseRef::Example { id: Id::new() },
            DiffPart::Body,
        )
        .await;
    assert_eq!(err(ghost).code(), "example.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_unknown_snapshot_is_missing() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/items").await;
    let ghost = Id::new();
    assert_eq!(
        err(c.diff(ghost, s).await).code(),
        "response.snapshot_missing"
    );
    assert_eq!(
        err(c.diff(s, ghost).await).code(),
        "response.snapshot_missing"
    );
    assert_eq!(
        err(c.filter(ghost, FilterLanguage::JsonPath, "$").await).code(),
        "response.snapshot_missing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_g_diff_past_deadline_times_out_without_a_page() {
    let _serial = crate::serial_guard();
    // A zero deadline is past before the bodies are read: a millisecond is not, once the
    // process is warm and nothing else runs (a 1 ms deadline let release diffs finish).
    let c = ctx_with(Duration::ZERO, worker_exe()).await;
    let (cur, prev) = c.pair("/distinct-a", "/distinct-b").await;
    let e = err(c.diff(cur, prev).await);
    assert_eq!(e.code(), "transform.timeout");
}

/// AC-08.g, deadline reached inside the line diff (the zero deadline above already trips
/// before the diff starts): two 400 000-line `a`/`b` bodies are read well within
/// 300 ms, but their full diff takes seconds (≈ 0.12 s release / 0.37 s debug for
/// 40 000 lines, growing ~quadratically); the approximate result the diff returns at
/// the deadline must never come back as a page.
#[tokio::test(flavor = "multi_thread")]
async fn ac08_g_deadline_reached_during_the_diff_is_a_timeout_not_an_approximate_diff() {
    let _serial = crate::serial_guard();
    let c = ctx_with(Duration::from_millis(300), worker_exe()).await;
    let (cur, prev) = c.pair("/coin-a", "/coin-b").await;
    let e = err(c.diff(cur, prev).await);
    assert_eq!(e.code(), "transform.timeout");
}

/// AC-08.c, rows from a pure deletion and a pure insertion (not a replacement).
#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_pure_deletion_and_insertion_number_their_own_side() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let shape = |rows: Vec<DiffRow>| -> Vec<_> {
        rows.into_iter()
            .map(|r| (r.kind, r.old_line, r.new_line, r.text))
            .collect()
    };
    // Given `a⏎b⏎c⏎` then `a⏎c⏎`: b is deleted
    assert_eq!(
        shape(c.diff_rows("/abc-lines", "/ac-lines").await),
        vec![
            (DiffKind::Equal, Some(1), Some(1), "a".to_owned()),
            (DiffKind::Delete, Some(2), None, "b".to_owned()),
            (DiffKind::Equal, Some(3), Some(2), "c".to_owned()),
        ]
    );
    // Given `a⏎c⏎` then `a⏎b⏎c⏎`: b is inserted
    assert_eq!(
        shape(c.diff_rows("/ac-lines", "/abc-lines").await),
        vec![
            (DiffKind::Equal, Some(1), Some(1), "a".to_owned()),
            (DiffKind::Insert, None, Some(2), "b".to_owned()),
            (DiffKind::Equal, Some(2), Some(3), "c".to_owned()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_i_closing_the_response_releases_derived_documents() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let tab = Id::new().to_string();
    c.send_in(&tab, "/abc-lines").await;
    let (cur, prev) = c.send_in(&tab, "/items").await;
    let filtered = c.doc(cur, FilterLanguage::JsonPath, "$.items").await;
    let diffed = c.diff(cur, prev.unwrap()).await.unwrap();
    c.e()
        .response_filter_text(filtered.id, 0, 10)
        .await
        .unwrap();
    c.e().response_diff_page(diffed.id, 0, 10).await.unwrap();

    c.e().close_response(&tab);
    assert_eq!(
        err(c.e().response_filter_text(filtered.id, 0, 10).await).code(),
        "response.document_missing"
    );
    assert_eq!(
        err(c.e().response_diff_page(diffed.id, 0, 10).await).code(),
        "response.document_missing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_j_binary_bodies_cannot_be_diffed() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (cur, prev) = c.pair("/items", "/png").await;
    assert_eq!(
        err(c.diff(cur, prev).await).code(),
        "response.unsupported_body"
    );
    assert_eq!(
        err(c.diff(prev, cur).await).code(),
        "response.unsupported_body"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_k_diff_pages_hold_at_most_1000_rows_and_count_all() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (cur, prev) = c.pair("/rows", "/rows-changed").await;
    let view = c.diff(cur, prev).await.unwrap();
    let first = c.e().response_diff_page(view.id, 0, 5000).await.unwrap();
    assert!(first.rows.len() <= 1000);
    assert_eq!(first.total_rows, 3001);
    let rows = c.rows(view.id).await;
    assert_eq!(rows.len(), 3001);
    assert_eq!(
        (
            count(&rows, DiffKind::Delete),
            count(&rows, DiffKind::Insert)
        ),
        (1, 1)
    );
}

// ---------- AC-11.d ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_pages_of_long_lines_stay_bounded() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let s = c.snapshot("/long-string").await;
    let doc = c.doc(s, FilterLanguage::JsonPath, "$.s").await;
    let page = c
        .e()
        .response_filter_text(doc.id, 0, u32::MAX)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    c.text(doc.id).await;

    let (cur, prev) = c.pair("/long-line", "/long-line-changed").await;
    let view = c.diff(cur, prev).await.unwrap();
    let page = c
        .e()
        .response_diff_page(view.id, 0, u32::MAX)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    let rows = c.rows(view.id).await;
    assert_eq!(
        (
            count(&rows, DiffKind::Delete),
            count(&rows, DiffKind::Insert)
        ),
        (1, 1),
        "one long line changed"
    );
    assert!(rows.iter().all(|r| r.old_line.max(r.new_line) == Some(1)));
}
