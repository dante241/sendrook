//! The cookie jar of an `Engine` (one per workspace) through `execute`: what sends
//! carry and store, persistence under `<data_dir>/cookies/<workspace_id>.json`, the
//! list/set/delete/clear calls with their revision, `CookiesChanged`, and the
//! cookie_store JSON import/export. Local servers only (127.0.0.1:0). Tests are named
//! after the clause they prove.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineEvent, EngineShared, ExecutionResult,
    SharedOptions,
};
use sendrook_model::{
    CookieRow, CookieSnapshot, HeaderOriginKind, Id, KeyValue, NewItem, ParentRef, RequestEdit,
    SentRequest, WorkspaceTemplate, from_yaml,
};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;

const MASK: &str = "***";
/// Value of the session cookie `sid` set by `/set`.
const SESSION_VALUE: &str = "sessval1";
/// Value of the persistent cookie `sid2` set by `/set`.
const PERSISTENT_VALUE: &str = "persval2";

// ---------- local server ----------

/// `(path, values of every Cookie header)` of each request received, in order.
type Log = Arc<Mutex<Vec<(String, Vec<String>)>>>;

fn route(path: &str) -> (&'static str, Vec<String>) {
    let p = path.split('?').next().unwrap_or(path);
    let set = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    match p {
        "/set" => (
            "200 OK",
            set(&[
                "sid=sessval1; Path=/",
                "sid2=persval2; Max-Age=3600; Path=/; HttpOnly; SameSite=Lax",
            ]),
        ),
        "/redirect" => ("302 Found", set(&["s=1; Path=/"])),
        "/api/set" => ("200 OK", set(&["p=1; Path=/api"])),
        "/expire" => ("200 OK", set(&["sid=; Max-Age=0; Path=/"])),
        "/past" => (
            "200 OK",
            set(&["old=1; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT"]),
        ),
        "/set-n" => ("200 OK", set(&["n=2; Path=/"])),
        _ => ("200 OK", vec![]),
    }
}

fn serve() -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let seen = Arc::clone(&seen);
            thread::spawn(move || {
                let head = read_head(&mut stream);
                let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
                let cookies = head
                    .split("\r\n")
                    .filter_map(|l| l.split_once(':'))
                    .filter(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                    .map(|(_, v)| v.trim().to_owned())
                    .collect();
                seen.lock().unwrap().push((path.clone(), cookies));
                let (status, set_cookies) = route(&path);
                let mut out =
                    format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: 2\r\n");
                if status.starts_with("302") {
                    out.push_str("Location: /landed\r\n");
                }
                for c in set_cookies {
                    out.push_str(&format!("Set-Cookie: {c}\r\n"));
                }
                out.push_str("\r\nok");
                let _ = stream.write_all(out.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    (base, log)
}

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

// ---------- engine fixture ----------

/// An engine whose shared options use `data_dir` (and keep settings in memory).
fn engine(data_dir: Option<&Path>) -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            data_dir: data_dir.map(Path::to_path_buf),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

struct Fx {
    e: Engine,
    dir: tempfile::TempDir,
    req: Id,
    base: String,
    log: Log,
}

/// A fresh workspace with one request `R` on an engine over `data_dir`.
async fn fx(data_dir: Option<&Path>) -> Fx {
    let e = engine(data_dir);
    let dir = tempfile::tempdir().unwrap();
    e.create_workspace(dir.path(), "Cookies", WorkspaceTemplate::Empty)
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
    let (base, log) = serve();
    Fx {
        e,
        dir,
        req,
        base,
        log,
    }
}

impl Fx {
    async fn set_headers(&self, headers: &[(&str, &str)]) {
        let rows = headers.iter().map(|(k, v)| KeyValue::new(*k, *v)).collect();
        self.e
            .edit_request(self.req, RequestEdit::Headers(rows))
            .await
            .unwrap();
    }

    /// Executes `path` on the local server; the request as sent.
    async fn send(&self, path: &str) -> SentRequest {
        send(&self.e, self.req, &format!("{}{path}", self.base)).await
    }

    /// Cookie header values of the last request the server got for `path`.
    fn seen(&self, path: &str) -> Vec<String> {
        seen(&self.log, path)
    }

    /// `<data_dir>/cookies/<workspace_id>.json`.
    fn jar_file(&self, data_dir: &Path) -> PathBuf {
        data_dir
            .join("cookies")
            .join(format!("{}.json", workspace_id(self.dir.path())))
    }
}

async fn send(e: &Engine, req: Id, url: &str) -> SentRequest {
    e.edit_request(req, RequestEdit::Url(url.to_owned()))
        .await
        .unwrap();
    match e
        .execute(req, Default::default(), CancellationToken::new())
        .await
    {
        Ok(ExecutionResult::Completed { sent, .. }) => sent,
        Ok(ExecutionResult::Cancelled) => panic!("unexpected Cancelled"),
        Err(err) => panic!("unexpected error {}: {err}", err.code()),
    }
}

fn seen(log: &Log, path: &str) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, _)| p == path)
        .map(|(_, c)| c.clone())
        .unwrap_or_else(|| panic!("the server never got {path}"))
}

/// Whether one of the Cookie header values carries the pair `pair` (`name=value`).
fn carries(cookies: &[String], pair: &str) -> bool {
    cookies
        .iter()
        .flat_map(|v| v.split(';'))
        .any(|p| p.trim() == pair)
}

/// `id` of the workspace manifest under `dir`.
fn workspace_id(dir: &Path) -> String {
    let text = fs::read_to_string(dir.join("sendrook.yaml")).unwrap();
    let manifest: serde_json::Value = from_yaml(&text).unwrap();
    manifest["id"].as_str().unwrap().to_owned()
}

fn cookie_headers(sent: &SentRequest) -> Vec<&sendrook_model::SentHeader> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("cookie"))
        .collect()
}

fn row(domain: &str, name: &str, value: &str) -> CookieRow {
    CookieRow {
        domain: domain.to_owned(),
        path: "/".to_owned(),
        name: name.to_owned(),
        value: value.to_owned(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        host_only: true,
        persistent: false,
    }
}

fn names(snap: &CookieSnapshot) -> Vec<String> {
    let mut names: Vec<String> = snap.cookies.iter().map(|c| c.name.clone()).collect();
    names.sort();
    names
}

fn code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_owned(),
    }
}

/// Every file under `dir`, recursively.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// Files under `dir` whose bytes contain `needle`.
fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
    walk(dir)
        .into_iter()
        .filter(|p| {
            fs::read(p)
                .unwrap_or_default()
                .windows(needle.len())
                .any(|w| w == needle.as_bytes())
        })
        .collect()
}

async fn next_change(rx: &mut Receiver<EngineEvent>) -> u64 {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("a CookiesChanged event within 5 s")
            .unwrap();
        if let EngineEvent::CookiesChanged { revision } = event {
            return revision;
        }
    }
}

/// No `CookiesChanged` waiting (after a short grace for a late emit).
async fn no_change(rx: &mut Receiver<EngineEvent>) {
    tokio::time::sleep(Duration::from_millis(300)).await;
    loop {
        match rx.try_recv() {
            Ok(EngineEvent::CookiesChanged { revision }) => {
                panic!("unexpected CookiesChanged {{ revision: {revision} }}")
            }
            Ok(_) => {}
            Err(TryRecvError::Empty) => return,
            Err(e) => panic!("{e}"),
        }
    }
}

// ---------- AC-14: sends ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_set_cookie_is_sent_next_time_from_the_jar() {
    let f = fx(None).await;
    f.send("/set").await;
    let sent = f.send("/plain").await;

    assert!(
        carries(&f.seen("/plain"), "sid=sessval1"),
        "{:?}",
        f.seen("/plain")
    );
    let jar_rows = cookie_headers(&sent);
    assert_eq!(jar_rows.len(), 1, "{:?}", sent.headers);
    assert_eq!(jar_rows[0].origin.kind, HeaderOriginKind::CookieJar);
    assert!(
        jar_rows[0].value.contains("sid=sessval1"),
        "{:?}",
        jar_rows[0]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_set_cookie_of_a_redirect_reaches_the_next_hop() {
    let f = fx(None).await;
    f.send("/redirect").await;
    assert!(
        carries(&f.seen("/landed"), "s=1"),
        "{:?}",
        f.seen("/landed")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_path_secure_max_age_and_past_expires_are_honoured() {
    let f = fx(None).await;

    f.send("/api/set").await;
    f.send("/other").await;
    assert!(!carries(&f.seen("/other"), "p=1"), "{:?}", f.seen("/other"));
    f.send("/api/x").await;
    assert!(carries(&f.seen("/api/x"), "p=1"), "{:?}", f.seen("/api/x"));

    let rev = f.e.cookies_list().await.unwrap().revision;
    let secure = CookieRow {
        secure: true,
        ..row("127.0.0.1", "sec", "1")
    };
    f.e.cookie_set(secure, rev).await.unwrap();
    f.send("/plain").await;
    assert!(
        !carries(&f.seen("/plain"), "sec=1"),
        "{:?}",
        f.seen("/plain")
    );

    f.send("/set").await;
    f.send("/expire").await;
    f.send("/after-expire").await;
    let after = f.seen("/after-expire");
    assert!(
        !after
            .iter()
            .any(|v| v.split(';').any(|p| p.trim().starts_with("sid="))),
        "{after:?}"
    );

    f.send("/past").await;
    f.send("/after-past").await;
    assert!(
        !carries(&f.seen("/after-past"), "old=1"),
        "{:?}",
        f.seen("/after-past")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_a_user_cookie_header_wins_but_set_cookie_is_still_stored() {
    let f = fx(None).await;
    f.send("/set").await;

    f.set_headers(&[("Cookie", "x=1")]).await;
    let sent = f.send("/set-n").await;
    assert_eq!(f.seen("/set-n"), vec!["x=1".to_owned()]);
    let rows = cookie_headers(&sent);
    assert_eq!(rows.len(), 1, "{:?}", sent.headers);
    assert_eq!(rows[0].origin.kind, HeaderOriginKind::Request);

    f.set_headers(&[]).await;
    f.send("/plain").await;
    assert!(carries(&f.seen("/plain"), "n=2"), "{:?}", f.seen("/plain"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_e_console_masks_jar_cookie_and_set_cookie_values() {
    let f = fx(None).await;
    f.send("/set").await;
    let set_entry = newest(&f.e);
    f.send("/plain").await;
    let plain_entry = newest(&f.e);

    let response = set_entry.response.as_ref().expect("a console response");
    let set_cookies: Vec<&String> = (response.headers.iter())
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| v)
        .collect();
    assert_eq!(set_cookies.len(), 2, "{:?}", response.headers);
    assert!(set_cookies.iter().all(|v| *v == MASK), "{set_cookies:?}");

    let sent = plain_entry.sent.as_ref().expect("a sent request");
    let jar = cookie_headers(sent);
    assert_eq!(jar.len(), 1, "{:?}", sent.headers);
    assert_eq!(jar[0].value, MASK);
    let all = serde_json::to_string(&plain_entry).unwrap();
    assert!(
        !all.contains(SESSION_VALUE) && !all.contains(PERSISTENT_VALUE),
        "{all}"
    );
}

fn newest(e: &Engine) -> sendrook_model::ConsoleEntry {
    let snap = e.console_list(Default::default());
    let id = snap.entries.first().expect("a console entry").id;
    e.console_get(id).unwrap()
}

// ---------- AC-15: list, persistence, edits ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_list_reports_session_and_persistent_cookies_with_their_attributes() {
    let f = fx(None).await;
    assert_eq!(f.e.cookies_list().await.unwrap().revision, 0);
    f.send("/set").await;
    let snap = f.e.cookies_list().await.unwrap();

    let sid = snap.cookies.iter().find(|c| c.name == "sid").expect("sid");
    assert_eq!(sid.value, SESSION_VALUE);
    assert_eq!((sid.domain.as_str(), sid.path.as_str()), ("127.0.0.1", "/"));
    assert!(!sid.persistent && sid.expires.is_none() && !sid.secure && !sid.http_only);

    let sid2 = snap
        .cookies
        .iter()
        .find(|c| c.name == "sid2")
        .expect("sid2");
    assert_eq!(sid2.value, PERSISTENT_VALUE);
    assert_eq!(
        (sid2.domain.as_str(), sid2.path.as_str()),
        ("127.0.0.1", "/")
    );
    assert!(sid2.persistent && sid2.http_only && !sid2.secure);
    assert_eq!(
        sid2.same_site.as_deref().map(str::to_lowercase),
        Some("lax".into())
    );
    let expires = sid2.expires.as_deref().expect("an expiry");
    let b = expires.as_bytes();
    assert!(
        b.len() >= 20 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':',
        "not RFC 3339: {expires}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_persistent_cookies_are_saved_0600_under_data_dir_never_in_the_workspace() {
    let data = tempfile::tempdir().unwrap();
    let f = fx(Some(data.path())).await;
    f.send("/set").await;

    let file = f.jar_file(data.path());
    let text =
        fs::read_to_string(&file).unwrap_or_else(|e| panic!("{} not written: {e}", file.display()));
    assert!(
        text.contains("sid2") && text.contains(PERSISTENT_VALUE),
        "{text}"
    );
    assert!(!text.contains(SESSION_VALUE), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{mode:o}");
    }
    for value in [SESSION_VALUE, PERSISTENT_VALUE] {
        let found = files_containing(f.dir.path(), value);
        assert!(found.is_empty(), "{value} in workspace files {found:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_a_new_engine_on_the_same_data_dir_sends_only_persistent_cookies() {
    let data = tempfile::tempdir().unwrap();
    let f = fx(Some(data.path())).await;
    f.send("/set").await;

    let e2 = engine(Some(data.path()));
    e2.open_workspace(f.dir.path()).await.unwrap();
    let snap = e2.cookies_list().await.unwrap();
    assert_eq!(snap.revision, 0, "a newly opened jar starts at revision 0");
    assert_eq!(names(&snap), vec!["sid2".to_owned()]);

    send(&e2, f.req, &format!("{}/reopened", f.base)).await;
    let cookies = f.seen("/reopened");
    assert!(carries(&cookies, "sid2=persval2"), "{cookies:?}");
    assert!(!carries(&cookies, "sid=sessval1"), "{cookies:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_set_delete_and_clear_edit_what_is_sent() {
    let f = fx(None).await;
    let rev = f.e.cookies_list().await.unwrap().revision;
    let snap =
        f.e.cookie_set(row("127.0.0.1", "a", "1"), rev)
            .await
            .unwrap();
    assert_eq!(names(&snap), vec!["a".to_owned()]);
    f.send("/after-set").await;
    assert!(
        carries(&f.seen("/after-set"), "a=1"),
        "{:?}",
        f.seen("/after-set")
    );

    let snap =
        f.e.cookie_delete("127.0.0.1".into(), "/".into(), "a".into(), snap.revision)
            .await
            .unwrap();
    assert!(snap.cookies.is_empty(), "{snap:?}");
    f.send("/after-delete").await;
    assert!(
        !carries(&f.seen("/after-delete"), "a=1"),
        "{:?}",
        f.seen("/after-delete")
    );

    let snap =
        f.e.cookie_set(row("127.0.0.1", "a", "1"), snap.revision)
            .await
            .unwrap();
    let snap =
        f.e.cookie_set(row("example.com", "b", "2"), snap.revision)
            .await
            .unwrap();
    let snap =
        f.e.cookies_clear(Some("127.0.0.1".into()), snap.revision)
            .await
            .unwrap();
    assert_eq!(names(&snap), vec!["b".to_owned()]);
    assert_eq!(snap.cookies[0].domain, "example.com");
    let snap = f.e.cookies_clear(None, snap.revision).await.unwrap();
    assert!(snap.cookies.is_empty(), "{snap:?}");
    assert_eq!(f.e.cookies_list().await.unwrap(), snap);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_a_stale_revision_is_refused_and_leaves_the_jar_alone() {
    let f = fx(None).await;
    let stale = f.e.cookies_list().await.unwrap().revision;
    f.send("/set").await;
    let before = f.e.cookies_list().await.unwrap();
    assert_ne!(before.revision, stale);

    let r = f.e.cookie_set(row("127.0.0.1", "a", "1"), stale).await;
    assert_eq!(code(r), "cookies.stale_revision");
    let r = (f.e)
        .cookie_delete("127.0.0.1".into(), "/".into(), "sid".into(), stale)
        .await;
    assert_eq!(code(r), "cookies.stale_revision");
    let r = f.e.cookies_clear(None, stale).await;
    assert_eq!(code(r), "cookies.stale_revision");
    assert_eq!(f.e.cookies_list().await.unwrap(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_every_change_bumps_the_revision_and_announces_it() {
    let f = fx(None).await;
    let mut rx = f.e.subscribe_events();
    assert_eq!(f.e.cookies_list().await.unwrap().revision, 0);

    f.send("/plain").await;
    no_change(&mut rx).await;
    assert_eq!(f.e.cookies_list().await.unwrap().revision, 0);

    f.send("/set").await;
    assert_eq!(next_change(&mut rx).await, 1);
    assert_eq!(f.e.cookies_list().await.unwrap().revision, 1);

    let snap = f.e.cookie_set(row("127.0.0.1", "a", "1"), 1).await.unwrap();
    assert_eq!(snap.revision, 2);
    assert_eq!(next_change(&mut rx).await, 2);

    let snap =
        f.e.cookie_delete("127.0.0.1".into(), "/".into(), "a".into(), 2)
            .await
            .unwrap();
    assert_eq!(snap.revision, 3);
    assert_eq!(next_change(&mut rx).await, 3);

    let snap = f.e.cookies_clear(None, 3).await.unwrap();
    assert_eq!(snap.revision, 4);
    assert_eq!(next_change(&mut rx).await, 4);
    no_change(&mut rx).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_without_data_dir_the_jar_stays_in_memory() {
    let home = tempfile::tempdir().unwrap();
    let e = Engine::with_shared(
        EngineShared::new(SharedOptions {
            settings_path: Some(home.path().join("settings.json")),
            data_dir: None,
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    e.create_workspace(dir.path(), "Mem", WorkspaceTemplate::Empty)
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
    let (base, log) = serve();
    send(&e, req, &format!("{base}/set")).await;
    send(&e, req, &format!("{base}/plain")).await;
    assert!(carries(&seen(&log, "/plain"), "sid2=persval2"));

    assert!(!home.path().join("cookies").exists());
    for root in [home.path(), dir.path()] {
        let found = files_containing(root, PERSISTENT_VALUE);
        assert!(found.is_empty(), "cookie written to {found:?}");
    }
}

// ---------- CLI cookie jar file ----------

#[tokio::test(flavor = "multi_thread")]
async fn export_json_holds_persistent_cookies_and_import_json_restores_them() {
    let f = fx(None).await;
    f.send("/set").await;
    let json = f.e.cookies_export_json().unwrap();
    assert!(json.contains(PERSISTENT_VALUE), "{json}");
    assert!(!json.contains(SESSION_VALUE), "{json}");

    let g = fx(None).await;
    g.e.cookies_import_json(json).unwrap();
    assert_eq!(
        names(&g.e.cookies_list().await.unwrap()),
        vec!["sid2".to_owned()]
    );
    g.send("/imported").await;
    assert!(
        carries(&g.seen("/imported"), "sid2=persval2"),
        "{:?}",
        g.seen("/imported")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn import_json_refuses_a_file_that_is_not_a_cookie_jar() {
    let f = fx(None).await;
    f.send("/set").await;
    let before = f.e.cookies_list().await.unwrap();
    let r = f.e.cookies_import_json("not a cookie jar {".to_owned());
    assert_eq!(code(r), "cookies.invalid_file");
    assert_eq!(f.e.cookies_list().await.unwrap(), before);
}
