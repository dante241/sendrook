//! Filter and diff on 50 MB spilled JSON bodies (AC-11; run with `--release`, time
//! budgets apply to release builds only).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    DiffKind, DiffPart, DiffRow, FilterLanguage, FilterSpec, Id, NewItem, ParentRef, RequestEdit,
    ResponseRef, TransformView, WorkspaceTemplate,
};

const PAGE_BYTES: usize = 256 * 1024;
const ITEMS: usize = 200_000;

/// ~50 MB pretty JSON, one item per line; item `changed` (if any) differs.
fn big_json(changed: Option<usize>) -> Vec<u8> {
    let pad = "x".repeat(220);
    let mut out = String::with_capacity(52 * 1024 * 1024);
    out.push_str("{\"items\": [\n");
    for i in 0..ITEMS {
        let name = if Some(i) == changed {
            "changed"
        } else {
            "same"
        };
        out.push_str(&format!(
            "  {{\"id\": {i}, \"name\": \"{name}\", \"pad\": \"{pad}\"}}"
        ));
        out.push_str(if i + 1 < ITEMS { ",\n" } else { "\n" });
    }
    out.push_str("]}\n");
    out.into_bytes()
}

fn big(changed: bool) -> &'static [u8] {
    static A: OnceLock<Vec<u8>> = OnceLock::new();
    static B: OnceLock<Vec<u8>> = OnceLock::new();
    if changed {
        B.get_or_init(|| big_json(Some(123_456)))
    } else {
        A.get_or_init(|| big_json(None))
    }
}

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
    let mut head = Vec::new();
    let mut chunk = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let body = big(String::from_utf8_lossy(&head).contains("/big-changed"));
    let header = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
}

struct Ctx {
    engine: Engine,
    request: Id,
    base: String,
    _dir: tempfile::TempDir,
}

/// Default deadline (30 s), worker = the test worker binary.
async fn ctx() -> Ctx {
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            transform_worker: Some(env!("CARGO_BIN_EXE_sendrook-transform-worker").into()),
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
        engine,
        request,
        base: serve(),
        _dir: dir,
    }
}

impl Ctx {
    async fn send_in(&self, tab: &str, path: &str) -> (Id, Option<Id>) {
        self.engine
            .edit_request(
                self.request,
                RequestEdit::Url(format!("{}{path}", self.base)),
            )
            .await
            .unwrap();
        let view = self
            .engine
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

    async fn filter(&self, snapshot: Id, language: FilterLanguage, expr: &str) -> TransformView {
        self.engine
            .response_filter(
                Id::new(),
                ResponseRef::Snapshot { id: snapshot },
                FilterSpec {
                    language,
                    expression: expr.into(),
                },
            )
            .await
            .unwrap_or_else(|e| panic!("{expr}: {} {e}", e.code()))
            .expect("not cancelled")
    }

    async fn text(&self, doc: Id) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let page = self
                .engine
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

    async fn rows(&self, doc: Id) -> Vec<DiffRow> {
        let mut rows = Vec::new();
        loop {
            let page = self
                .engine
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
}

fn release() -> bool {
    !cfg!(debug_assertions)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_json_path_finds_the_last_item_of_a_spilled_50mb_body() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (s, _) = c.send_in("a", "/big").await;
    let t = Instant::now();
    let doc = c
        .filter(s, FilterLanguage::JsonPath, "$.items[199999].id")
        .await;
    let elapsed = t.elapsed();
    let value: serde_json::Value = serde_json::from_str(&c.text(doc.id).await.join("\n")).unwrap();
    assert_eq!(value, serde_json::json!([199_999]));
    if release() {
        assert!(elapsed <= Duration::from_secs(5), "{elapsed:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_jq_counts_200k_items_within_the_default_deadline() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (s, _) = c.send_in("b", "/big").await;
    let t = Instant::now();
    let doc = c.filter(s, FilterLanguage::Jq, ".items | length").await;
    let elapsed = t.elapsed();
    assert_eq!(c.text(doc.id).await, vec!["200000"]);
    if release() {
        assert!(elapsed <= Duration::from_secs(15), "{elapsed:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_diff_of_two_50mb_bodies_is_exact_or_times_out() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    c.send_in("c", "/big").await;
    let (cur, prev) = c.send_in("c", "/big-changed").await;
    let result = c
        .engine
        .response_diff(
            Id::new(),
            ResponseRef::Snapshot { id: cur },
            ResponseRef::Snapshot { id: prev.unwrap() },
            DiffPart::Body,
        )
        .await;
    match result {
        Ok(view) => {
            let rows = c.rows(view.expect("not cancelled").id).await;
            let changed: Vec<_> = rows.iter().filter(|r| r.kind != DiffKind::Equal).collect();
            assert_eq!(changed.len(), 2, "{changed:?}");
            assert!(changed[0].kind == DiffKind::Delete && changed[0].text.contains("\"same\""));
            assert!(changed[1].kind == DiffKind::Insert && changed[1].text.contains("\"changed\""));
            assert_eq!(changed[0].old_line, changed[1].new_line);
        }
        Err(e) => assert_eq!(e.code(), "transform.timeout"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_no_page_returns_a_whole_50mb_body() {
    let _serial = crate::serial_guard();
    let c = ctx().await;
    let (s, _) = c.send_in("d", "/big").await;
    let doc = c.filter(s, FilterLanguage::JsonPath, "$.items").await;
    let page = c
        .engine
        .response_filter_text(doc.id, 0, u32::MAX)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);

    let doc = c.filter(s, FilterLanguage::Jq, ".items").await;
    let page = c
        .engine
        .response_filter_text(doc.id, 0, u32::MAX)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);

    c.send_in("d", "/big-changed").await;
    let (cur, prev) = c.send_in("d", "/big").await;
    if let Ok(Some(view)) = c
        .engine
        .response_diff(
            Id::new(),
            ResponseRef::Snapshot { id: cur },
            ResponseRef::Snapshot { id: prev.unwrap() },
            DiffPart::Body,
        )
        .await
    {
        let page = c
            .engine
            .response_diff_page(view.id, 0, u32::MAX)
            .await
            .unwrap();
        assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    }
}
