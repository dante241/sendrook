//! The in-memory request console: one redacted entry per send, bounded
//! retention, copy limits and revision-based invalidation.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::m2::{
    Events, Harness, Reply, Window, Ws, closed_url, create, harness, harness_at, invoke, new_id,
    ok, on_window, send, serve, set_headers, set_url, start_send, wait_for, wait_terminal,
    workspace,
};

const SECRET: &str = "abcQ7";
const PREVIEW_MAX: usize = 16 * 1024;
const ENTRY_MAX: usize = 64 * 1024;

fn route(path: &str) -> Reply {
    let p = path.split('?').next().unwrap_or(path);
    match p {
        "/ok" => Reply::json(r#"{"ok":true}"#).header("X-Server", "acceptance"),
        "/first" => Reply::new(200, "text/plain", "first body"),
        "/second" => Reply::new(200, "text/plain", "second body"),
        "/boom" => Reply::new(500, "text/plain", "server exploded"),
        "/echo" => Reply::new(
            200,
            "text/plain",
            format!("your token is {SECRET}, keep it"),
        ),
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
        "/fat" => (0..20).fold(Reply::json("{}"), |r, i| {
            r.header(&format!("X-Fat-{i}"), &"f".repeat(10 * 1024))
        }),
        // A full 16 KiB preview and nothing to cut: the entry stays ~17 KiB.
        "/wide" => Reply::new(200, "text/plain", "w".repeat(16 * 1024)),
        _ if p.starts_with("/slow") => Reply::json("{}").delayed(Duration::from_secs(2)),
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
    let ws = workspace(&h.main, &format!("{base}/ok"));
    Ctx { h, ws, base }
}

fn list(w: &Window) -> Value {
    ok(
        w,
        "console_list",
        json!({ "filter": { "query": "", "outcome": null, "level": null } }),
    )
}

fn entries(w: &Window) -> Vec<Value> {
    list(w)["entries"].as_array().unwrap().clone()
}

fn get(w: &Window, id: &Value) -> Value {
    ok(w, "console_get", json!({ "id": id }))
}

fn is_ulid(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 26
            && s.chars()
                .all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
    })
}

impl Ctx {
    fn w(&self) -> &Window {
        &self.h.main
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// Sends `path` in a fresh tab; returns the terminal event.
    fn send(&self, path: &str) -> Value {
        set_url(self.w(), &self.ws.request, &self.url(path));
        send(self.w(), &new_id(), &self.ws.request)
    }

    /// The newest entry's full record. `console_list` is newest-first; `started_unix_ms`
    /// ties within one millisecond and ULIDs are random within it, so neither orders.
    fn last(&self) -> Value {
        let list = entries(self.w());
        get(self.w(), &list.first().expect("an entry")["id"])
    }
}

fn header<'a>(headers: &'a Value, name: &str) -> Vec<&'a str> {
    headers
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .map(|h| h["value"].as_str().unwrap())
        .collect()
}

// ---------------------------------------------------------------- recording

#[test]
fn every_send_records_its_own_entry() {
    let c = ctx();
    c.send("/ok");
    c.send("/ok");
    let list = entries(c.w());
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|e| is_ulid(&e["id"])));
    assert_ne!(list[0]["id"], list[1]["id"]);
    assert!(list.iter().all(|e| e["request_id"] == json!(c.ws.request)));
}

#[test]
fn completed_entries_hold_the_wire_response_and_a_preview_even_for_errors() {
    let c = ctx();
    c.send("/boom");
    let e = c.last();
    assert_eq!(e["outcome"], "completed");
    assert_eq!(e["method"], "GET");
    assert!(e["url"].as_str().unwrap().ends_with("/boom"));
    assert!(e["sent"].is_object(), "{e}");
    assert_eq!(e["response"]["status"], 500);
    assert!(e["response"]["headers"].is_array());
    assert!(e["response"]["size"].is_object() && e["response"]["timing"].is_object());
    assert_eq!(e["response"]["body"]["text"], "server exploded");
    assert!(e["error"].is_null());
}

#[test]
fn connection_failures_are_failed_entries_without_a_wire() {
    let c = ctx();
    set_url(c.w(), &c.ws.request, &format!("{}/x", closed_url()));
    let failed = send(c.w(), &new_id(), &c.ws.request);
    let code = failed["Failed"]["code"].clone();
    assert!(
        code.as_str().is_some_and(|s| s.starts_with("http.")),
        "{failed}"
    );
    let e = c.last();
    assert_eq!(e["outcome"], "failed");
    assert_eq!(e["error"]["code"], code);
    assert!(e["sent"].is_null());
}

#[test]
fn cancelled_entries_have_no_error() {
    let c = ctx();
    set_url(c.w(), &c.ws.request, &c.url("/slow"));
    let tab = new_id();
    let ev = start_send(c.w(), &tab, &c.ws.request);
    std::thread::sleep(Duration::from_millis(300));
    ok(c.w(), "request_cancel", json!({ "tabId": tab }));
    assert_eq!(
        wait_terminal(&ev, Duration::from_secs(10)),
        json!("Cancelled")
    );
    let e = c.last();
    assert_eq!(e["outcome"], "cancelled");
    assert!(e["error"].is_null());
}

#[test]
fn resolve_warnings_stay_on_failed_and_cancelled_entries() {
    let c = ctx();
    let warned = |e: &Value| {
        e["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "request.path_param_empty")
    };
    set_url(c.w(), &c.ws.request, &format!("{}/users/:id", closed_url()));
    send(c.w(), &new_id(), &c.ws.request);
    let failed = c.last();
    assert_eq!(failed["outcome"], "failed");
    assert!(warned(&failed), "{failed}");

    set_url(c.w(), &c.ws.request, &c.url("/slow/:id"));
    let tab = new_id();
    let ev = start_send(c.w(), &tab, &c.ws.request);
    std::thread::sleep(Duration::from_millis(300));
    ok(c.w(), "request_cancel", json!({ "tabId": tab }));
    wait_terminal(&ev, Duration::from_secs(10));
    let cancelled = c.last();
    assert_eq!(cancelled["outcome"], "cancelled");
    assert!(warned(&cancelled), "{cancelled}");
}

#[test]
fn entries_outlive_closed_tabs_switched_workspaces_and_later_sends() {
    let c = ctx();
    let tab = new_id();
    set_url(c.w(), &c.ws.request, &c.url("/first"));
    send(c.w(), &tab, &c.ws.request);
    let first = c.last();
    ok(c.w(), "response_close", json!({ "tabId": tab }));
    let other = workspace(c.w(), &c.url("/ok"));
    assert_eq!(get(c.w(), &first["id"]), first);

    ok(c.w(), "workspace_open", json!({ "path": c.ws.dir.path() }));
    set_url(c.w(), &c.ws.request, &c.url("/second"));
    send(c.w(), &tab, &c.ws.request);
    assert_eq!(
        get(c.w(), &first["id"])["response"]["body"]["text"],
        "first body"
    );
    drop(other);
}

#[test]
fn script_logs_are_empty() {
    let c = ctx();
    c.send("/ok");
    assert_eq!(c.last()["script_logs"], json!([]));
}

fn contains_bytes(dir: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    let Ok(read) = fs::read_dir(dir) else {
        return hits;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            hits.extend(contains_bytes(&p, needle));
        } else if fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle)) {
            hits.push(p.display().to_string());
        }
    }
    hits
}

#[test]
fn the_console_is_never_written_to_disk_and_empties_on_restart() {
    let data = tempfile::tempdir().unwrap();
    let base = serve(route);
    let ws;
    {
        let h = harness_at(data.path());
        ws = workspace(&h.main, &format!("{base}/ok?marker=consolemarker42"));
        send(&h.main, &new_id(), &ws.request);
        assert_eq!(entries(&h.main).len(), 1);
        // The request history is a separate persistent store, not the console.
        let hits = contains_bytes(data.path(), b"consolemarker42");
        assert!(
            hits.iter().all(|p| Path::new(p)
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("history.sqlite"))),
            "{hits:?}"
        );
        let names: Vec<String> = fs::read_dir(data.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_lowercase())
            .collect();
        assert!(names.iter().all(|n| !n.contains("console")), "{names:?}");
        assert!(contains_bytes(&ws.dir.path().join(".sendrook"), b"consolemarker42").is_empty());
    }
    let h = harness_at(data.path());
    assert!(entries(&h.main).is_empty());
    drop(ws);
}

#[test]
fn entries_start_running_and_finish_exactly_once() {
    let c = ctx();
    set_url(c.w(), &c.ws.request, &c.url("/slow"));
    let ev = start_send(c.w(), &new_id(), &c.ws.request);
    let running = wait_for(Duration::from_secs(2), || {
        entries(c.w())
            .into_iter()
            .find(|e| e["outcome"] == "running")
    });
    let running = running.expect("a running entry while the send is in flight");
    wait_terminal(&ev, Duration::from_secs(10));
    let done = get(c.w(), &running["id"]);
    assert_eq!(done["outcome"], "completed");
    std::thread::sleep(Duration::from_millis(300));
    let list = entries(c.w());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["outcome"], "completed");
}

#[test]
fn one_console_collects_sends_from_every_workspace() {
    let base = serve(route);
    let h = harness();
    let a = workspace(&h.main, &format!("{base}/ok"));
    let b_dir = tempfile::tempdir().unwrap();
    h.ok(
        "workspace_create",
        json!({ "parent": b_dir.path(), "name": "Second", "template": "Empty", "git": false, "gitignore": false }),
    );
    let coll = create(&h.main, json!("Workspace"), "Collection", "C");
    let b_req = create(
        &h.main,
        json!({ "Collection": coll }),
        "Request",
        "B request",
    );
    set_url(&h.main, &b_req, &format!("{base}/ok"));
    let w2 = h.open_workspace_window(&h.main, a.dir.path());

    send(&h.main, &new_id(), &b_req);
    send(&w2, &new_id(), &a.request);
    let list = entries(&h.main);
    let names: BTreeSet<(String, String)> = list
        .iter()
        .map(|e| {
            (
                e["request_id"].as_str().unwrap().to_string(),
                e["workspace_name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            (b_req.clone(), "Second".to_string()),
            (a.request.clone(), "Acceptance".to_string())
        ])
    );
    assert_eq!(entries(&w2).len(), 2);
}

// ---------------------------------------------------------------- redaction

#[test]
fn credential_headers_are_masked_with_names_and_order_kept() {
    let c = ctx();
    set_headers(
        c.w(),
        &c.ws.request,
        &[
            ("Authorization", "Bearer abc"),
            ("cookie", "s=1"),
            ("Set-Cookie", "t=2"),
            ("Proxy-Authorization", "Basic p"),
            ("X-API-Key", "k1"),
            ("API-Key", "k2"),
            ("x-api-key", "k3"),
            ("X-Plain", "visible"),
        ],
    );
    c.send("/ok");
    let e = c.last();
    assert_eq!(e["redacted"], true);
    let sent = &e["sent"]["headers"];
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
        assert!(values.iter().all(|v| *v == "***"), "{name}: {values:?}");
    }
    assert_eq!(header(sent, "x-api-key").len(), 2, "duplicates kept");
    assert_eq!(header(sent, "X-Plain"), vec!["visible"]);
    let names: Vec<&str> = sent
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["name"].as_str().unwrap())
        .collect();
    let pos = |n: &str| names.iter().position(|x| *x == n).unwrap();
    assert!(
        pos("Authorization") < pos("cookie") && pos("cookie") < pos("X-Plain"),
        "{names:?}"
    );
}

#[test]
fn url_credentials_and_secret_query_values_are_masked() {
    let c = ctx();
    let port_url = c.url("");
    let with_user = port_url.replacen("http://", "http://u:p@", 1);
    let query = "token=abc&q=1&api_key=k&access_token=a&refresh_token=r&apikey=z&password=pw&client_secret=cs";
    set_url(c.w(), &c.ws.request, &format!("{with_user}/x?{query}"));
    send(c.w(), &new_id(), &c.ws.request);
    let e = c.last();
    let want = format!(
        "{port_url}/x?token=***&q=1&api_key=***&access_token=***&refresh_token=***&apikey=***&password=***&client_secret=***"
    );
    assert_eq!(e["url"], json!(want));
    if e["sent"].is_object() {
        assert_eq!(e["sent"]["url"], json!(want));
    }
}

#[test]
fn known_secrets_are_masked_in_previews_and_errors() {
    let c = ctx();
    set_url(
        c.w(),
        &c.ws.request,
        &c.url(&format!("/echo?token={SECRET}")),
    );
    send(c.w(), &new_id(), &c.ws.request);
    let e = c.last();
    let preview = e["response"]["body"]["text"].as_str().unwrap();
    assert!(
        preview.contains("***") && !preview.contains(SECRET),
        "{preview}"
    );

    set_url(
        c.w(),
        &c.ws.request,
        &format!("{}/x?token={SECRET}", closed_url()),
    );
    send(c.w(), &new_id(), &c.ws.request);
    let e = c.last();
    assert_eq!(e["outcome"], "failed");
    assert!(!e["error"].to_string().contains(SECRET), "{}", e["error"]);
}

#[test]
fn previews_are_bounded_utf8_and_skip_binary_bodies() {
    let c = ctx();
    c.send("/accented");
    let body = &c.last()["response"]["body"];
    let text = body["text"].as_str().unwrap();
    assert!(text.len() <= PREVIEW_MAX && text.len() > PREVIEW_MAX - 4);
    assert_eq!(body["truncated"], true);
    assert_eq!(body["original_bytes"], json!(1 + 20_000 * 2));

    c.send("/png");
    let body = &c.last()["response"]["body"];
    assert_eq!(body["omitted"], true);
    assert!(body["text"].is_null());

    c.send("/large");
    let body = &c.last()["response"]["body"];
    assert!(body["text"].as_str().unwrap().len() <= PREVIEW_MAX);
    assert_eq!(body["truncated"], true);
}

#[test]
fn retention_keeps_the_newest_256_entries_within_the_byte_budget() {
    let c = ctx();
    for _ in 0..300 {
        c.send("/ok");
    }
    let snap = list(c.w());
    assert_eq!(snap["entries"].as_array().unwrap().len(), 256);
    assert_eq!(snap["evicted_count"], 44);

    let c = ctx();
    for _ in 0..200 {
        c.send("/fat");
    }
    let snap = list(c.w());
    assert!(
        snap["retained_bytes"].as_u64().unwrap() <= 8 * 1024 * 1024,
        "{}",
        snap["retained_bytes"]
    );
    let e = c.last();
    assert!(serde_json::to_vec(&e).unwrap().len() <= ENTRY_MAX);
    assert_eq!(e["truncated"], true);
}

/// Every send's events reach the listener registered just before it while the console
/// forwarder emits `console://changed` (which no Rust listener takes) on another thread.
#[test]
fn sends_amid_concurrent_console_changes_all_deliver_their_events() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let c = ctx();
    let stop = Arc::new(AtomicBool::new(false));
    let (w, halt) = (c.w().clone(), Arc::clone(&stop));
    let noise = std::thread::spawn(move || {
        while !halt.load(Ordering::SeqCst) {
            ok(&w, "console_clear", json!({}));
        }
    });
    for _ in 0..300 {
        let ev = start_send(c.w(), &new_id(), &c.ws.request);
        wait_terminal(&ev, Duration::from_secs(10));
    }
    stop.store(true, Ordering::SeqCst);
    noise.join().unwrap();
}

#[test]
fn copying_entries_returns_redacted_json_in_the_requested_order() {
    let c = ctx();
    set_headers(c.w(), &c.ws.request, &[("Authorization", "Bearer abc")]);
    c.send("/first");
    let id1 = c.last()["id"].clone();
    c.send("/second");
    let id2 = c.last()["id"].clone();
    let text = ok(c.w(), "console_copy", json!({ "ids": [id2, id1] }));
    let copied: Value = serde_json::from_str(text.as_str().unwrap()).unwrap();
    let ids: Vec<Value> = copied
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].clone())
        .collect();
    assert_eq!(ids, vec![id2, id1]);
    assert!(!text.as_str().unwrap().contains("Bearer abc"));
    let empty = ok(c.w(), "console_copy", json!({ "ids": [] }));
    assert_eq!(
        serde_json::from_str::<Value>(empty.as_str().unwrap()).unwrap(),
        json!([])
    );
}

#[test]
fn copy_refuses_oversized_or_unknown_selections() {
    let c = ctx();
    c.send("/ok");
    let id = c.last()["id"].clone();
    let many: Vec<Value> = std::iter::repeat_n(id.clone(), 257).collect();
    let e = invoke(c.w(), "console_copy", json!({ "ids": many })).unwrap_err();
    assert_eq!(e["code"], "engine.console_limit");
    assert!(e["detail"].get("limit").is_some(), "{e}");

    let ghost = new_id();
    let e = invoke(c.w(), "console_copy", json!({ "ids": [id, ghost] })).unwrap_err();
    assert_eq!(e["code"], "engine.console_missing");
    assert_eq!(e["detail"]["id"], json!(ghost));

    // `/fat` entries are cut to ≤ 64 KiB by shortening every header to 256 bytes first
    // (~6 KiB each), so 40 of them stay under 1 MiB; 100 untruncated ~17 KiB entries
    // make a > 1 MiB selection (AC-19.g) within the 256-id cap.
    for _ in 0..100 {
        c.send("/wide");
    }
    let ids: Vec<Value> = entries(c.w()).iter().map(|e| e["id"].clone()).collect();
    let e = invoke(c.w(), "console_copy", json!({ "ids": ids })).unwrap_err();
    assert_eq!(e["code"], "engine.console_limit");
}

#[test]
fn failed_entries_never_expose_the_authorization_value() {
    let c = ctx();
    set_headers(c.w(), &c.ws.request, &[("Authorization", "Bearer abc")]);
    set_url(c.w(), &c.ws.request, &format!("{}/x", closed_url()));
    send(c.w(), &new_id(), &c.ws.request);
    let e = c.last();
    assert_eq!(e["outcome"], "failed");
    let text = serde_json::to_string(&e).unwrap();
    assert!(!text.contains("abc"), "{text}");
    assert!(!e["error"]["detail"].to_string().contains("abc"));
}

// ---------------------------------------------------------------- invalidation

fn revisions(ev: &Events) -> Vec<u64> {
    ev.all()
        .iter()
        .map(|p| p["revision"].as_u64().unwrap())
        .collect()
}

#[test]
fn every_console_change_bumps_the_revision_and_reaches_every_window() {
    let c = ctx();
    let w2 = c.h.open_workspace_window(c.w(), c.ws.dir.path());
    let on_main = on_window(c.w(), "console://changed");
    let on_second = on_window(&w2, "console://changed");
    let r0 = list(c.w())["revision"].as_u64().unwrap();

    c.send("/ok"); // add + finish
    let after_send = list(c.w())["revision"].as_u64().unwrap();
    assert!(after_send >= r0 + 2, "{r0} -> {after_send}");
    ok(c.w(), "console_clear", json!({}));
    let after_clear = list(c.w())["revision"].as_u64().unwrap();
    assert!(after_clear > after_send);

    for ev in [&on_main, &on_second] {
        let got = wait_for(Duration::from_secs(5), || {
            revisions(ev).contains(&after_clear).then(|| ev.all())
        })
        .expect("console://changed reaches every window");
        for payload in &got {
            let keys: Vec<&String> = payload.as_object().unwrap().keys().collect();
            assert_eq!(keys, vec!["revision"], "{payload}");
        }
        let revs = revisions(ev);
        assert!(revs.windows(2).all(|w| w[0] < w[1]), "{revs:?}");
    }
}

#[test]
fn the_list_reports_the_current_revision() {
    let c = ctx();
    let ev = on_window(c.w(), "console://changed");
    c.send("/ok");
    std::thread::sleep(Duration::from_millis(300));
    let last = *revisions(&ev).last().unwrap();
    assert_eq!(list(c.w())["revision"].as_u64(), Some(last));
}

#[test]
fn clear_empties_the_console_and_late_finishers_stay_out() {
    let c = ctx();
    c.send("/ok");
    let id = c.last()["id"].clone();
    let before = list(c.w())["revision"].as_u64().unwrap();
    let revision = ok(c.w(), "console_clear", json!({}));
    let snap = list(c.w());
    assert!(snap["entries"].as_array().unwrap().is_empty());
    assert!(snap["revision"].as_u64().unwrap() > before);
    assert_eq!(revision, snap["revision"]);
    let e = invoke(c.w(), "console_get", json!({ "id": id })).unwrap_err();
    assert_eq!(e["code"], "engine.console_missing");

    set_url(c.w(), &c.ws.request, &c.url("/slow"));
    let ev = start_send(c.w(), &new_id(), &c.ws.request);
    wait_for(Duration::from_secs(2), || {
        (!entries(c.w()).is_empty()).then_some(())
    });
    ok(c.w(), "console_clear", json!({}));
    wait_terminal(&ev, Duration::from_secs(10));
    std::thread::sleep(Duration::from_millis(200));
    assert!(entries(c.w()).is_empty());
}

#[test]
fn a_flood_of_changes_still_ends_on_the_current_revision() {
    let c = ctx();
    let ev = on_window(c.w(), "console://changed");
    for _ in 0..3000 {
        ok(c.w(), "console_clear", json!({}));
    }
    let current = list(c.w())["revision"].as_u64().unwrap();
    let seen = wait_for(Duration::from_secs(10), || {
        (revisions(&ev).last() == Some(&current)).then_some(())
    });
    assert!(
        seen.is_some(),
        "last event {:?} != current {current}",
        revisions(&ev).last()
    );
}

/// AC-20.d with a lag that really happens: the window's listener holds the adapter's
/// forwarder inside its first `console://changed` while 20 more changes overflow the
/// one-slot channel; once released, the forwarder still delivers the current revision
/// (fewer events than changes proves the lagged branch ran).
#[test]
fn a_lagged_forwarder_still_delivers_the_current_revision() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use tauri::Listener;

    let c = ctx();
    let seen = Arc::new(Mutex::new(Vec::<u64>::new()));
    let held = Arc::new(AtomicBool::new(false));
    // The first event is held until every change below is made (not for a fixed
    // time), so the overflow happens however slow the machine is.
    let released = Arc::new(AtomicBool::new(false));
    let (sink, hold, go) = (Arc::clone(&seen), Arc::clone(&held), Arc::clone(&released));
    c.w().listen("console://changed", move |e| {
        let v: Value = serde_json::from_str(e.payload()).unwrap();
        sink.lock().unwrap().push(v["revision"].as_u64().unwrap());
        if !hold.swap(true, Ordering::SeqCst) {
            let _ = wait_for(Duration::from_secs(10), || {
                go.load(Ordering::SeqCst).then_some(())
            });
        }
    });

    ok(c.w(), "console_clear", json!({}));
    wait_for(Duration::from_secs(5), || {
        held.load(Ordering::SeqCst).then_some(())
    })
    .expect("the first change reaches the listener");
    let changes = 20;
    for _ in 0..changes {
        ok(c.w(), "console_clear", json!({}));
    }
    let current = list(c.w())["revision"].as_u64().unwrap();
    released.store(true, Ordering::SeqCst);
    let got = wait_for(Duration::from_secs(5), || {
        let s = seen.lock().unwrap().clone();
        (s.last() == Some(&current)).then_some(s)
    });
    let all = seen.lock().unwrap().clone();
    let got = got.unwrap_or_else(|| panic!("never got revision {current}: {all:?}"));
    assert!(
        got.len() < changes + 1,
        "the forwarder did not lag ({} events for {} changes)",
        got.len(),
        changes + 1
    );
    assert!(got.windows(2).all(|w| w[0] < w[1]), "{got:?}");
}

/// One app's listener held inside its `console://changed` does not hold back the
/// events of another app in the same process (both share one async runtime).
#[test]
fn a_held_listener_does_not_delay_another_apps_events() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::Listener;

    let held_app = ctx();
    let other = ctx();
    let held = Arc::new(AtomicBool::new(false));
    let released = Arc::new(AtomicBool::new(false));
    let (hold, go) = (Arc::clone(&held), Arc::clone(&released));
    held_app.w().listen("console://changed", move |_| {
        hold.store(true, Ordering::SeqCst);
        let _ = wait_for(Duration::from_secs(10), || {
            go.load(Ordering::SeqCst).then_some(())
        });
    });
    ok(held_app.w(), "console_clear", json!({}));
    wait_for(Duration::from_secs(5), || {
        held.load(Ordering::SeqCst).then_some(())
    })
    .expect("the first app's listener is held");

    let ev = on_window(other.w(), "console://changed");
    let revision = ok(other.w(), "console_clear", json!({})).as_u64().unwrap();
    let delivered = wait_for(Duration::from_secs(5), || {
        revisions(&ev).contains(&revision).then_some(())
    });
    released.store(true, Ordering::SeqCst);
    assert!(
        delivered.is_some(),
        "the other app's change waited for the held listener"
    );
}

// ---------------------------------------------------------------- engine-level

mod engine_level {
    use super::*;
    use sendrook_engine::{CancellationToken, Engine};
    use sendrook_model::{ConsoleFilter, NewItem, ParentRef, RequestEdit, WorkspaceTemplate};

    fn all() -> ConsoleFilter {
        serde_json::from_value(json!({ "query": "", "outcome": null, "level": null })).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_through_execute_and_tabs_are_both_recorded_and_debug_output_is_redacted() {
        let base = serve(route);
        let e = Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        e.create_workspace(dir.path(), "Engine", WorkspaceTemplate::Empty)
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
        e.edit_request(req, RequestEdit::Url(format!("{base}/ok")))
            .await
            .unwrap();
        e.execute(req, Default::default(), CancellationToken::new())
            .await
            .unwrap();
        e.send_for_tab("tab-a", req, Default::default(), CancellationToken::new())
            .await
            .unwrap();
        let snap = serde_json::to_value(e.console_list(all())).unwrap();
        let ids: BTreeSet<String> = snap["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids.len(), 2, "{snap}");

        e.edit_request(
            req,
            RequestEdit::Headers(vec![sendrook_model::KeyValue::new(
                "Authorization",
                "Bearer abc",
            )]),
        )
        .await
        .unwrap();
        e.edit_request(req, RequestEdit::Url(format!("{}/x", closed_url())))
            .await
            .unwrap();
        let _ = e
            .execute(req, Default::default(), CancellationToken::new())
            .await;
        let snap = serde_json::to_value(e.console_list(all())).unwrap();
        let failed = snap["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["outcome"] == "failed")
            .expect("failed entry")
            .clone();
        let id: sendrook_model::Id = serde_json::from_value(failed["id"].clone()).unwrap();
        let entry = e.console_get(id).unwrap();
        assert!(!format!("{entry:?}").contains("abc"));
        assert!(!serde_json::to_string(&entry).unwrap().contains("abc"));
    }
}
