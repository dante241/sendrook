//! Response snapshots, JSONPath/jq filters and line diffs through the IPC
//! commands, plus the engine-level deadline knob (`SharedOptions`).
#![allow(
    clippy::await_holding_lock,
    reason = "worker_lock serialises tests that count worker processes"
)]

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::m2::{
    Harness, Reply, Window, Ws, closed_url, harness, invoke, new_id, ok, send, send_url, serve,
    start_send, wait_for, wait_terminal, worker_children, worker_lock, workspace,
};

const PAGE_BYTES: usize = 256 * 1024;
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0,
];
const SPILL_TAIL: &[u8] = b"       \n";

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

/// ~50 MB pretty JSON, one item per line: `{"items":[\n{...},\n...]}`; item `changed` differs.
fn big_json(changed: Option<usize>) -> Vec<u8> {
    let pad = "x".repeat(220);
    let mut out = String::with_capacity(52 * 1024 * 1024);
    out.push_str("{\"items\": [\n");
    for i in 0..200_000usize {
        let name = if Some(i) == changed {
            "changed"
        } else {
            "same"
        };
        out.push_str(&format!(
            "  {{\"id\": {i}, \"name\": \"{name}\", \"pad\": \"{pad}\"}}"
        ));
        out.push_str(if i + 1 < 200_000 { ",\n" } else { "\n" });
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

fn many_items(n: usize) -> String {
    let items: Vec<String> = (0..n)
        .map(|i| format!("{{\"id\":{i},\"name\":\"item {i}\",\"tags\":[\"a\",\"b\"]}}"))
        .collect();
    format!("{{\"items\":[{}]}}", items.join(","))
}

fn route(path: &str) -> Reply {
    match path {
        "/items" => Reply::json(r#"{"items":[{"id":1},{"id":2}]}"#),
        "/big-int" => Reply::json(r#"{"n":12345678901234567890}"#),
        "/min-int" => Reply::json(r#"{"n":-9223372036854775808}"#),
        "/abc" => Reply::json("abc"),
        "/ax" => Reply::json(r#"{"a":"x"}"#),
        "/png" => Reply::new(200, "image/png", PNG.to_vec()),
        "/many" => Reply::json(many_items(3000)),
        "/abc-lines" => Reply::new(200, "text/plain", "a\nb\nc\n"),
        "/abc-upper" => Reply::new(200, "text/plain", "a\nB\nc\n"),
        "/crlf" => Reply::new(200, "text/plain", "a\r\nb\r\n"),
        "/lf" => Reply::new(200, "text/plain", "a\nb\n"),
        "/no-final-newline" => Reply::new(200, "text/plain", "a\nb"),
        "/rows" => Reply::new(200, "text/plain", numbered(3000, None)),
        "/rows-changed" => Reply::new(200, "text/plain", numbered(3000, Some(1500))),
        "/big" => Reply::json(big(false).to_vec()),
        "/spill" => Reply::json([big(false), SPILL_TAIL].concat()),
        "/big-changed" => Reply::json(big(true).to_vec()),
        "/slow" => Reply::json(r#"{"ok":true}"#).delayed(Duration::from_secs(3)),
        _ => Reply::new(404, "text/plain", "nope"),
    }
}

struct Ctx {
    h: Harness,
    ws: Ws,
    base: String,
}

fn ctx() -> Ctx {
    let base = serve(route);
    let h = harness();
    let ws = workspace(&h.main, &format!("{base}/items"));
    Ctx { h, ws, base }
}

fn snap(id: &str) -> Value {
    json!({ "type": "snapshot", "id": id })
}

impl Ctx {
    fn w(&self) -> &Window {
        &self.h.main
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// Sends `path` in `tab`; returns the completed view.
    fn view(&self, tab: &str, path: &str) -> Value {
        send_url(self.w(), &self.ws.request, tab, &self.url(path))
    }

    /// Sends `path` in a fresh tab; returns its snapshot id.
    fn snapshot(&self, path: &str) -> String {
        let v = self.view(&new_id(), path);
        v["snapshot_id"].as_str().unwrap().to_string()
    }

    fn filter(&self, snapshot: &str, lang: &str, expr: &str) -> Result<Value, Value> {
        filter_from(self.w(), &new_id(), snapshot, lang, expr)
    }

    fn doc(&self, snapshot: &str, lang: &str, expr: &str) -> String {
        let view = self
            .filter(snapshot, lang, expr)
            .unwrap_or_else(|e| panic!("{lang} {expr}: {e}"));
        view["id"].as_str().unwrap().to_string()
    }

    fn page(&self, doc: &str, start: u64, count: u32) -> Result<Value, Value> {
        invoke(
            self.w(),
            "response_filter_text",
            json!({ "document": doc, "start": start, "count": count }),
        )
    }

    /// Every line of a filter document, read page by page.
    fn text(&self, doc: &str) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let page = self.page(doc, lines.len() as u64, 1000).unwrap();
            assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
            let got = page["lines"].as_array().unwrap();
            lines.extend(got.iter().map(|l| l.as_str().unwrap().to_string()));
            if got.is_empty() || lines.len() as u64 >= page["total_lines"].as_u64().unwrap() {
                return lines;
            }
        }
    }

    fn diff(&self, current: Value, baseline: Value) -> Result<Value, Value> {
        invoke(
            self.w(),
            "response_diff",
            json!({ "job": new_id(), "current": current, "baseline": baseline }),
        )
    }

    /// Every row of a diff document, read page by page.
    fn rows(&self, doc: &str) -> Vec<Value> {
        let mut rows = Vec::new();
        loop {
            let page = ok(
                self.w(),
                "response_diff_page",
                json!({ "document": doc, "start": rows.len() as u64, "count": 1000 }),
            );
            assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
            let got = page["rows"].as_array().unwrap();
            assert!(got.len() <= 1000);
            rows.extend(got.iter().cloned());
            if got.is_empty() || rows.len() as u64 >= page["total_rows"].as_u64().unwrap() {
                return rows;
            }
        }
    }

    /// Sends `old` then `new` in one tab; returns (current, previous) snapshot ids.
    fn pair(&self, old: &str, new: &str) -> (String, String) {
        let tab = new_id();
        let first = self.view(&tab, old);
        let second = self.view(&tab, new);
        (
            second["snapshot_id"].as_str().unwrap().to_string(),
            first["snapshot_id"].as_str().unwrap().to_string(),
        )
    }

    fn diff_rows(&self, old: &str, new: &str) -> Vec<Value> {
        let (cur, prev) = self.pair(old, new);
        let view = self.diff(snap(&cur), snap(&prev)).unwrap();
        self.rows(view["id"].as_str().unwrap())
    }
}

fn filter_from(
    w: &Window,
    job: &str,
    snapshot: &str,
    lang: &str,
    expr: &str,
) -> Result<Value, Value> {
    invoke(
        w,
        "response_filter",
        json!({
            "job": job,
            "source": snap(snapshot),
            "spec": { "language": lang, "expression": expr }
        }),
    )
}

fn kinds(rows: &[Value]) -> Vec<(String, Value, Value, String)> {
    rows.iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_string(),
                r["old_line"].clone(),
                r["new_line"].clone(),
                r["text"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn count_kind(rows: &[Value], kind: &str) -> usize {
    rows.iter().filter(|r| r["kind"] == kind).count()
}

// ---------------------------------------------------------------- JSONPath

#[test]
fn json_path_filter_produces_a_single_json_array_document() {
    let c = ctx();
    let s = c.snapshot("/items");
    let doc = c.doc(&s, "json_path", "$.items[*].id");
    let page = c.page(&doc, 0, 1000).unwrap();
    let text = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), json!([1, 2]));
}

#[test]
fn json_path_without_matches_produces_an_empty_array() {
    let c = ctx();
    let s = c.snapshot("/items");
    let doc = c.doc(&s, "json_path", "$.nope");
    let text = c.text(&doc).join("\n");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), json!([]));
}

#[test]
fn json_path_keeps_every_digit_of_64_bit_integers() {
    let c = ctx();
    let s = c.snapshot("/big-int");
    assert!(
        c.text(&c.doc(&s, "json_path", "$.n"))
            .join("\n")
            .contains("12345678901234567890")
    );
    let s = c.snapshot("/min-int");
    assert!(
        c.text(&c.doc(&s, "json_path", "$.n"))
            .join("\n")
            .contains("-9223372036854775808")
    );
}

#[test]
fn malformed_json_path_is_an_invalid_filter_naming_the_language() {
    let c = ctx();
    let s = c.snapshot("/items");
    let e = c.filter(&s, "json_path", "$.items[").unwrap_err();
    assert_eq!(e["code"], "response.invalid_filter");
    assert_eq!(e["detail"]["language"], "json_path");
}

#[test]
fn filtering_a_non_json_or_binary_body_reports_why() {
    let c = ctx();
    let s = c.snapshot("/abc");
    let e = c.filter(&s, "json_path", "$").unwrap_err();
    assert_eq!(e["code"], "response.invalid_json");
    assert!(
        e["detail"].get("line").is_some() && e["detail"].get("column").is_some(),
        "{e}"
    );

    let s = c.snapshot("/png");
    let e = c.filter(&s, "json_path", "$").unwrap_err();
    assert_eq!(e["code"], "response.unsupported_body");
}

#[test]
fn filter_pages_are_bounded_and_a_closed_document_is_gone() {
    let c = ctx();
    let s = c.snapshot("/many");
    let doc = c.doc(&s, "json_path", "$.items[*]");
    let page = c.page(&doc, 0, 5000).unwrap();
    assert!(page["total_lines"].as_u64().unwrap() > 1000);
    assert!(page["lines"].as_array().unwrap().len() <= 1000);
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);

    ok(c.w(), "response_document_close", json!({ "document": doc }));
    let e = c.page(&doc, 0, 10).unwrap_err();
    assert_eq!(e["code"], "response.document_missing");
}

#[test]
fn json_path_runs_inside_the_engine_process() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/big");
    let w = c.w().clone();
    let job =
        std::thread::spawn(move || filter_from(&w, &new_id(), &s, "json_path", "$.items[*].pad"));
    let mut seen = 0;
    while !job.is_finished() {
        seen = seen.max(worker_children());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(job.join().unwrap().is_ok());
    assert_eq!(seen.max(worker_children()), 0, "JSONPath spawned a process");
}

// ---------------------------------------------------------------- jq

#[test]
fn jq_writes_one_compact_line_per_output() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    assert_eq!(c.text(&c.doc(&s, "jq", ".items[] | .id")), vec!["1", "2"]);
}

#[test]
fn jq_without_outputs_produces_an_empty_document() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    for expr in ["empty", ".items[] | select(.id > 9)"] {
        let view = c.filter(&s, "jq", expr).unwrap();
        assert_eq!(view["total_lines"], 0, "{expr}");
    }
}

#[test]
fn jq_runs_in_one_worker_process_that_is_gone_after_cancel() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    assert_eq!(c.text(&c.doc(&s, "jq", ".items | length")), vec!["2"]);
    assert_eq!(worker_children(), 0, "a finished jq leaves no worker");

    let job_id = new_id();
    let w = c.w().clone();
    let (sid, jid) = (s.clone(), job_id.clone());
    let job = std::thread::spawn(move || {
        filter_from(&w, &jid, &sid, "jq", "reduce range(1e13) as $x (0; .)")
    });
    let running = wait_for(Duration::from_secs(10), || {
        (worker_children() == 1).then_some(())
    });
    assert!(running.is_some(), "exactly one worker while jq runs");
    assert_eq!(worker_children(), 1);

    let cancelled = ok(c.w(), "response_transform_cancel", json!({ "job": job_id }));
    assert_eq!(cancelled, json!(true));
    assert_eq!(
        job.join().unwrap().unwrap(),
        Value::Null,
        "cancelled filter returns null"
    );
    let gone = wait_for(Duration::from_secs(5), || {
        (worker_children() == 0).then_some(())
    });
    assert!(gone.is_some(), "worker killed and reaped");
}

#[test]
fn jq_cannot_read_input_environment_or_modules() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    for expr in ["input", "$ENV", "env", "import \"x\" as y; ."] {
        let e = c.filter(&s, "jq", expr).unwrap_err();
        assert_eq!(e["code"], "response.invalid_filter", "{expr}: {e}");
    }
}

#[test]
fn jq_syntax_and_runtime_errors_are_distinguished() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    let e = c.filter(&s, "jq", ".[").unwrap_err();
    assert_eq!(e["code"], "response.invalid_filter");
    assert_eq!(e["detail"]["language"], "jq");

    let s = c.snapshot("/ax");
    let e = c.filter(&s, "jq", ".a + 1").unwrap_err();
    assert_eq!(e["code"], "response.filter_runtime");
}

#[test]
fn reusing_a_running_job_id_is_refused() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/items");
    let job_id = new_id();
    let w = c.w().clone();
    let (sid, jid) = (s.clone(), job_id.clone());
    let job = std::thread::spawn(move || {
        filter_from(&w, &jid, &sid, "jq", "reduce range(1e13) as $x (0; .)")
    });
    wait_for(Duration::from_secs(10), || {
        (worker_children() == 1).then_some(())
    });
    let e = filter_from(c.w(), &job_id, &s, "jq", ".").unwrap_err();
    assert_eq!(e["code"], "response.job_exists");
    ok(c.w(), "response_transform_cancel", json!({ "job": job_id }));
    let _ = job.join();
}

// ---------------------------------------------------------------- snapshots

#[test]
fn second_success_in_a_tab_points_back_to_the_first_snapshot() {
    let c = ctx();
    let tab = new_id();
    let first = c.view(&tab, "/items");
    let second = c.view(&tab, "/ax");
    assert!(first["snapshot_id"].is_string());
    assert_ne!(first["snapshot_id"], second["snapshot_id"]);
    assert_eq!(second["previous_snapshot_id"], first["snapshot_id"]);
    assert_eq!(second["source"], json!({ "type": "live" }));
}

#[test]
fn failed_or_cancelled_sends_keep_the_current_snapshots() {
    let c = ctx();
    let tab = new_id();
    let first = c.view(&tab, "/items");
    let second = c.view(&tab, "/ax");
    let (cur, prev) = (second["snapshot_id"].clone(), first["snapshot_id"].clone());

    crate::m2::set_url(c.w(), &c.ws.request, &format!("{}/x", closed_url()));
    let failed = send(c.w(), &tab, &c.ws.request);
    assert!(failed.get("Failed").is_some(), "{failed}");

    crate::m2::set_url(c.w(), &c.ws.request, &c.url("/slow"));
    let ev = start_send(c.w(), &tab, &c.ws.request);
    std::thread::sleep(Duration::from_millis(300));
    ok(c.w(), "request_cancel", json!({ "tabId": tab }));
    assert_eq!(
        wait_terminal(&ev, Duration::from_secs(10)),
        json!("Cancelled")
    );

    // Both snapshots are still the tab's current/previous: diffable, and the next success rotates from them.
    assert!(
        c.diff(snap(cur.as_str().unwrap()), snap(prev.as_str().unwrap()))
            .is_ok()
    );
    let third = c.view(&tab, "/items");
    assert_eq!(third["previous_snapshot_id"], cur);
}

#[test]
fn closing_a_response_releases_snapshots_documents_and_spill_files() {
    let c = ctx();
    let tab = new_id();
    let first = c.view(&tab, "/items");
    let second = c.view(&tab, "/spill");
    let (cur, prev) = (
        second["snapshot_id"].as_str().unwrap().to_string(),
        first["snapshot_id"].as_str().unwrap().to_string(),
    );
    let doc = c.doc(&prev, "json_path", "$.items");
    // A length no other test serves, so concurrent tests' spill files are not counted.
    let len = (big(false).len() + SPILL_TAIL.len()) as u64;
    let spilled = |dir: &std::path::Path| -> usize {
        fn walk(dir: &std::path::Path, len: u64, n: &mut usize) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, len, n);
                } else if e.metadata().is_ok_and(|m| m.len() == len) {
                    *n += 1;
                }
            }
        }
        let mut n = 0;
        walk(dir, len, &mut n);
        n
    };
    let roots = [std::env::temp_dir(), c.h.data.clone()];
    let before: usize = roots.iter().map(|r| spilled(r)).sum();

    ok(c.w(), "response_close", json!({ "tabId": tab }));
    for id in [&cur, &prev] {
        let e = c.filter(id, "json_path", "$").unwrap_err();
        assert_eq!(e["code"], "response.snapshot_missing");
    }
    assert_eq!(
        c.page(&doc, 0, 10).unwrap_err()["code"],
        "response.document_missing"
    );
    let after = wait_for(Duration::from_secs(5), || {
        let n: usize = roots.iter().map(|r| spilled(r)).sum();
        (n < before.max(1)).then_some(n)
    });
    assert!(
        before == 0 || after.is_some(),
        "spill file of the closed response still on disk"
    );
}

// ---------------------------------------------------------------- diff

#[test]
fn line_diff_numbers_both_sides() {
    let c = ctx();
    let rows = c.diff_rows("/abc-lines", "/abc-upper");
    assert_eq!(
        kinds(&rows),
        vec![
            ("equal".into(), json!(1), json!(1), "a".into()),
            ("delete".into(), json!(2), Value::Null, "b".into()),
            ("insert".into(), Value::Null, json!(2), "B".into()),
            ("equal".into(), json!(3), json!(3), "c".into()),
        ]
    );
}

#[test]
fn identical_bodies_diff_to_equal_rows_only() {
    let c = ctx();
    let rows = c.diff_rows("/abc-lines", "/abc-lines");
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| r["kind"] == "equal"), "{rows:?}");
}

#[test]
fn diff_keeps_line_endings_and_a_missing_final_newline() {
    let c = ctx();
    let rows = c.diff_rows("/crlf", "/lf");
    assert!(
        count_kind(&rows, "insert") + count_kind(&rows, "delete") > 0,
        "CRLF is not normalised"
    );

    let rows = c.diff_rows("/lf", "/no-final-newline");
    assert_eq!(rows.last().unwrap()["newline"], json!(false));
}

#[test]
fn unknown_snapshot_ids_are_reported_missing() {
    let c = ctx();
    let s = c.snapshot("/items");
    let ghost = new_id();
    assert_eq!(
        c.diff(snap(&ghost), snap(&s)).unwrap_err()["code"],
        "response.snapshot_missing"
    );
    assert_eq!(
        c.filter(&ghost, "json_path", "$").unwrap_err()["code"],
        "response.snapshot_missing"
    );
}

#[test]
fn binary_bodies_cannot_be_diffed() {
    let c = ctx();
    let (cur, prev) = c.pair("/items", "/png");
    assert_eq!(
        c.diff(snap(&cur), snap(&prev)).unwrap_err()["code"],
        "response.unsupported_body"
    );
}

#[test]
fn diff_pages_hold_at_most_a_thousand_rows_and_count_them_all() {
    let c = ctx();
    let (cur, prev) = c.pair("/rows", "/rows-changed");
    let view = c.diff(snap(&cur), snap(&prev)).unwrap();
    let doc = view["id"].as_str().unwrap();
    let first = ok(
        c.w(),
        "response_diff_page",
        json!({ "document": doc, "start": 0, "count": 5000 }),
    );
    assert!(first["rows"].as_array().unwrap().len() <= 1000);
    assert_eq!(first["total_rows"], json!(3001));
    let rows = c.rows(doc);
    assert_eq!(rows.len(), 3001);
    assert_eq!(
        (count_kind(&rows, "delete"), count_kind(&rows, "insert")),
        (1, 1)
    );
}

// ---------------------------------------------------------------- 50 MB bodies

#[test]
fn json_path_finds_the_last_of_200k_items_in_a_spilled_body() {
    let c = ctx();
    let s = c.snapshot("/big");
    let t = Instant::now();
    let doc = c.doc(&s, "json_path", "$.items[199999].id");
    let elapsed = t.elapsed();
    assert!(c.text(&doc).join("\n").contains("199999"));
    if !cfg!(debug_assertions) {
        assert!(elapsed <= Duration::from_secs(5), "{elapsed:?}");
    }
}

#[test]
fn jq_counts_200k_items_within_the_default_deadline() {
    let _lock = worker_lock();
    let c = ctx();
    let s = c.snapshot("/big");
    let t = Instant::now();
    let doc = c.doc(&s, "jq", ".items | length");
    let elapsed = t.elapsed();
    assert_eq!(c.text(&doc), vec!["200000"]);
    if !cfg!(debug_assertions) {
        assert!(elapsed <= Duration::from_secs(15), "{elapsed:?}");
    }
}

#[test]
fn diff_of_two_large_bodies_is_exact_or_times_out() {
    let c = ctx();
    let (cur, prev) = c.pair("/big", "/big-changed");
    match c.diff(snap(&cur), snap(&prev)) {
        Ok(view) => {
            let rows = c.rows(view["id"].as_str().unwrap());
            assert_eq!(
                (count_kind(&rows, "delete"), count_kind(&rows, "insert")),
                (1, 1)
            );
        }
        Err(e) => assert_eq!(e["code"], "transform.timeout"),
    }
}

#[test]
fn no_page_command_returns_a_whole_large_body() {
    let c = ctx();
    let s = c.snapshot("/big");
    let doc = c.doc(&s, "json_path", "$.items");
    let page = c.page(&doc, 0, u32::MAX).unwrap();
    assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    let (cur, prev) = c.pair("/big-changed", "/big");
    if let Ok(view) = c.diff(snap(&cur), snap(&prev)) {
        let page = ok(
            c.w(),
            "response_diff_page",
            json!({ "document": view["id"], "start": 0, "count": u32::MAX }),
        );
        assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
    }
}

// ---------------------------------------------------------------- engine deadline

mod deadline {
    use super::*;
    use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions};
    use sendrook_model::{DiffPart, FilterSpec, Id, ResponseRef};

    fn engine(deadline: Duration) -> Engine {
        Engine::with_shared(
            EngineShared::new(SharedOptions {
                transform_worker: Some(crate::m2::worker_exe()),
                transform_deadline: deadline,
                ..SharedOptions::new(sendrook_test_support::memory_stores())
            })
            .unwrap(),
        )
    }

    async fn snapshot(e: &Engine, request: Id, url: &str) -> Value {
        e.edit_request(request, sendrook_model::RequestEdit::Url(url.into()))
            .await
            .unwrap();
        let view = e
            .send_for_tab(
                &new_id(),
                request,
                Default::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("completed");
        serde_json::to_value(view).unwrap()["snapshot_id"].clone()
    }

    async fn setup(deadline: Duration) -> (Engine, Id, tempfile::TempDir, String) {
        let base = serve(route);
        let e = engine(deadline);
        let dir = tempfile::tempdir().unwrap();
        e.create_workspace(dir.path(), "D", sendrook_model::WorkspaceTemplate::Empty)
            .await
            .unwrap();
        let (coll, _) = e
            .create_item(
                sendrook_model::ParentRef::Workspace,
                sendrook_model::NewItem::Collection,
                "C",
                None,
            )
            .await
            .unwrap();
        let (req, _) = e
            .create_item(
                sendrook_model::ParentRef::Collection(coll),
                sendrook_model::NewItem::Request,
                "R",
                None,
            )
            .await
            .unwrap();
        (e, req, dir, base)
    }

    fn reference(id: &Value) -> ResponseRef {
        serde_json::from_value(json!({ "type": "snapshot", "id": id })).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn jq_past_the_deadline_times_out_and_its_worker_is_reaped() {
        let _lock = worker_lock();
        let (e, req, _dir, base) = setup(Duration::from_secs(1)).await;
        let s = snapshot(&e, req, &format!("{base}/items")).await;
        let spec: FilterSpec =
            serde_json::from_value(json!({ "language": "jq", "expression": "def f: f; f" }))
                .unwrap();
        let err = e
            .response_filter(Id::new(), reference(&s), spec)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "transform.timeout");
        let gone = wait_for(Duration::from_secs(5), || {
            (worker_children() == 0).then_some(())
        });
        assert!(
            gone.is_some(),
            "worker killed and reaped after the deadline"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn diff_past_the_deadline_times_out_without_a_page() {
        let (e, req, _dir, base) = setup(Duration::from_millis(1)).await;
        let old = snapshot(&e, req, &format!("{base}/big")).await;
        let new = snapshot(&e, req, &format!("{base}/big-changed")).await;
        let err = e
            .response_diff(Id::new(), reference(&new), reference(&old), DiffPart::Body)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "transform.timeout");
    }
}
