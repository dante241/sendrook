//! AC-15 over IPC: `cookie_list`/`cookie_set`/`cookie_delete`/`cookie_clear`
//! with CAS revision, persistence under the app data dir, and
//! `cookies://changed` reaching only the windows of the changed workspace.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

use crate::m3b::{
    Events, Harness, Server, WAIT, Window, Ws, code, err, files, harness, ok, on_window, send,
    set_url, workspace,
};

/// `/set` sets session cookie `sess=sessval` and persistent `keep=keepval`
/// (`Max-Age=3600`); every response body is the request's `Cookie` (or `-`).
fn cookie_server() -> Server {
    Server::with(Duration::ZERO, |hit| {
        let headers = if hit.path().starts_with("/set") {
            vec![
                "Set-Cookie: sess=sessval; Path=/".to_string(),
                "Set-Cookie: keep=keepval; Path=/; Max-Age=3600".to_string(),
            ]
        } else {
            vec![]
        };
        let body = hit.header("cookie").unwrap_or_else(|| "-".into());
        ("200 OK", headers, "text/plain", body)
    })
}

fn list(w: &Window) -> Value {
    ok(w, "cookie_list", json!({}))
}

fn rev(snapshot: &Value) -> u64 {
    snapshot["revision"]
        .as_u64()
        .expect("CookieSnapshot.revision")
}

fn named<'a>(snapshot: &'a Value, name: &str) -> Option<&'a Value> {
    snapshot["cookies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
}

fn row(domain: &str, name: &str, value: &str) -> Value {
    json!({
        "domain": domain,
        "path": "/",
        "name": name,
        "value": value,
        "expires": null,
        "secure": false,
        "http_only": false,
        "same_site": null,
        "host_only": true,
        "persistent": false,
    })
}

/// Workspace whose request hits `/set` on `srv`, sent once.
fn with_cookies(h: &Harness, srv: &Server) -> Ws {
    let ws = workspace(&h.main, &format!("{}/set", srv.base));
    send(&h.main, &ws.request);
    ws
}

/// The `Cookie` header the server saw on the latest request (after one more send to `/echo`).
fn cookie_on_next_send(h: &Harness, ws: &Ws, srv: &Server) -> Option<String> {
    set_url(&h.main, &ws.request, &format!("{}/echo", srv.base));
    send(&h.main, &ws.request);
    srv.hits().last().unwrap().header("cookie")
}

#[test]
fn ac15_a_cookie_list_has_session_and_persistent_cookies() {
    let h = harness();
    let srv = cookie_server();
    with_cookies(&h, &srv);
    let snap = list(&h.main);
    let sess = named(&snap, "sess").expect("session cookie listed");
    assert_eq!(sess["value"], "sessval");
    assert_eq!(sess["domain"], "127.0.0.1");
    assert_eq!(sess["path"], "/");
    assert_eq!(sess["persistent"], false);
    assert!(sess["expires"].is_null(), "{sess}");
    for key in ["secure", "http_only", "same_site", "host_only"] {
        assert!(sess.get(key).is_some(), "row lacks {key}: {sess}");
    }
    let keep = named(&snap, "keep").expect("persistent cookie listed");
    assert_eq!(keep["persistent"], true);
    let expires = keep["expires"].as_str().expect("expires set");
    assert!(
        expires.len() >= 20 && expires.contains('T'),
        "RFC 3339: {expires}"
    );
}

#[test]
fn ac15_b_persistent_cookies_saved_in_data_dir_not_in_workspace() {
    let h = harness();
    let srv = cookie_server();
    let ws = with_cookies(&h, &srv);
    let path = h
        .data
        .path()
        .join("cookies")
        .join(format!("{}.json", ws.id()));
    let text = crate::m3b::wait_for(WAIT, || fs::read_to_string(&path).ok())
        .unwrap_or_else(|| panic!("{} not written", path.display()));
    assert!(text.contains("keepval"), "{text}");
    assert!(!text.contains("sessval"), "session cookie on disk: {text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "cookie file mode {mode:o}");
    }
    for (rel, bytes) in files(&ws.root()) {
        let s = String::from_utf8_lossy(&bytes);
        assert!(
            !s.contains("keepval") && !s.contains("sessval"),
            "{rel} holds a cookie"
        );
    }
}

#[test]
fn ac15_d_cookie_set_delete_clear_over_ipc_drive_the_wire() {
    let h = harness();
    let srv = cookie_server();
    let ws = workspace(&h.main, &format!("{}/echo", srv.base));

    let snap = list(&h.main);
    let snap = ok(
        &h.main,
        "cookie_set",
        json!({ "row": row("127.0.0.1", "a", "1"), "expectedRevision": rev(&snap) }),
    );
    assert!(named(&snap, "a").is_some(), "{snap}");
    assert_eq!(
        cookie_on_next_send(&h, &ws, &srv).as_deref(),
        Some("a=1"),
        "set cookie is sent"
    );

    let snap = list(&h.main);
    let snap = ok(
        &h.main,
        "cookie_delete",
        json!({ "domain": "127.0.0.1", "path": "/", "name": "a", "expectedRevision": rev(&snap) }),
    );
    assert!(named(&snap, "a").is_none(), "{snap}");
    assert_eq!(cookie_on_next_send(&h, &ws, &srv), None, "deleted cookie");

    let snap = list(&h.main);
    let snap = ok(
        &h.main,
        "cookie_set",
        json!({ "row": row("127.0.0.1", "b", "2"), "expectedRevision": rev(&snap) }),
    );
    let snap = ok(
        &h.main,
        "cookie_set",
        json!({ "row": row("example.test", "c", "3"), "expectedRevision": rev(&snap) }),
    );
    let snap = ok(
        &h.main,
        "cookie_clear",
        json!({ "domain": "127.0.0.1", "expectedRevision": rev(&snap) }),
    );
    assert!(named(&snap, "b").is_none(), "domain cleared: {snap}");
    assert!(named(&snap, "c").is_some(), "other domain kept: {snap}");

    let snap = ok(
        &h.main,
        "cookie_clear",
        json!({ "domain": null, "expectedRevision": rev(&snap) }),
    );
    assert_eq!(snap["cookies"].as_array().unwrap().len(), 0, "{snap}");
}

#[test]
fn ac15_e_stale_revision_is_rejected_and_jar_unchanged() {
    let h = harness();
    let srv = cookie_server();
    with_cookies(&h, &srv);
    let before = list(&h.main);
    let stale = rev(&before) + 7;
    for (cmd, args) in [
        (
            "cookie_set",
            json!({ "row": row("127.0.0.1", "x", "9"), "expectedRevision": stale }),
        ),
        (
            "cookie_delete",
            json!({ "domain": "127.0.0.1", "path": "/", "name": "sess", "expectedRevision": stale }),
        ),
        (
            "cookie_clear",
            json!({ "domain": null, "expectedRevision": stale }),
        ),
    ] {
        let e = err(&h.main, cmd, args);
        assert_eq!(code(&e), "cookies.stale_revision", "{cmd}: {e}");
        assert_eq!(list(&h.main), before, "{cmd} changed the jar");
    }
}

fn expect_revision(ev: &Events, label: &str, revision: u64) {
    assert!(
        ev.wait_match(WAIT, |v| v["revision"].as_u64() == Some(revision))
            .is_some(),
        "{label} got no cookies://changed {{revision: {revision}}}: {:?}",
        ev.all()
    );
}

#[test]
fn ac15_f_cookies_changed_reaches_only_windows_of_that_workspace() {
    let h = harness();
    let srv = cookie_server();
    let a = workspace(&h.main, &format!("{}/set", srv.base));
    let b = workspace(&h.main, &format!("{}/set", srv.base));
    h.ok("workspace_open", json!({ "path": a.dir.path() }));
    let on_b = h.open_workspace_window(&h.main, b.dir.path());
    let also_a = h.open_request_window(&h.main, &a.request);
    std::thread::sleep(Duration::from_millis(500));

    let main_ev = on_window(&h.main, "cookies://changed");
    let a_ev = on_window(&also_a, "cookies://changed");
    let b_ev = on_window(&on_b, "cookies://changed");

    // A send that stores cookies.
    let r0 = rev(&list(&h.main));
    send(&h.main, &a.request);
    let r1 = rev(&list(&h.main));
    assert!(r1 > r0, "Set-Cookie bumps the revision");
    expect_revision(&main_ev, "main", r1);
    expect_revision(&a_ev, "second window of A", r1);

    // An edit from the second window of A reaches the first.
    let snap = ok(
        &also_a,
        "cookie_set",
        json!({ "row": row("127.0.0.1", "z", "1"), "expectedRevision": r1 }),
    );
    assert_eq!(rev(&snap), r1 + 1);
    expect_revision(&main_ev, "main", r1 + 1);
    expect_revision(&a_ev, "second window of A", r1 + 1);

    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        b_ev.len(),
        0,
        "workspace B's window received {:?}",
        b_ev.all()
    );
}

#[test]
fn ac15_f_every_cookie_command_bumps_revision_and_emits() {
    let h = harness();
    let srv = cookie_server();
    workspace(&h.main, &format!("{}/echo", srv.base));
    let ev = on_window(&h.main, "cookies://changed");
    let r = rev(&list(&h.main));

    let snap = ok(
        &h.main,
        "cookie_set",
        json!({ "row": row("127.0.0.1", "a", "1"), "expectedRevision": r }),
    );
    assert_eq!(rev(&snap), r + 1);
    expect_revision(&ev, "after cookie_set", r + 1);

    let snap = ok(
        &h.main,
        "cookie_delete",
        json!({ "domain": "127.0.0.1", "path": "/", "name": "a", "expectedRevision": r + 1 }),
    );
    assert_eq!(rev(&snap), r + 2);
    expect_revision(&ev, "after cookie_delete", r + 2);

    let snap = ok(
        &h.main,
        "cookie_set",
        json!({ "row": row("127.0.0.1", "b", "2"), "expectedRevision": r + 2 }),
    );
    assert_eq!(rev(&snap), r + 3);
    expect_revision(&ev, "after second cookie_set", r + 3);

    let snap = ok(
        &h.main,
        "cookie_clear",
        json!({ "domain": null, "expectedRevision": r + 3 }),
    );
    assert_eq!(rev(&snap), r + 4);
    expect_revision(&ev, "after cookie_clear", r + 4);
}
