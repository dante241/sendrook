//! AC-14 (cookie jar on the wire, redirects, rules, user Cookie, console) and AC-15
//! (snapshot, persistence under data_dir, CRUD with revisions, events).

use std::path::Path;
use std::time::Duration;

use sendrook_engine::{EngineEvent, SharedOptions};
use sendrook_http::CookieJar;
use sendrook_model::{CookieRow, HeaderOriginKind, Item, Request};

use crate::m3b::common::*;

fn jar_ws(reqs: Vec<Request>) -> sendrook_model::Workspace {
    workspace(vec![collection(
        "C",
        reqs.into_iter().map(Item::Request).collect(),
    )])
}

fn get(base: &str, path: &str) -> Request {
    request(path, "GET", &format!("{base}{path}"))
}

async fn send_url(fx: &Fx, ids: &[sendrook_model::Id]) {
    for id in ids {
        let _ = fx.ok(*id).await;
    }
}

fn set_server(cookies: &'static [&'static str]) -> Server {
    serve(move |h| {
        if h.path() == "/set" {
            let mut r = Reply::ok();
            for c in cookies {
                r = r.header("Set-Cookie", c);
            }
            r
        } else {
            Reply::ok()
        }
    })
}

#[tokio::test]
async fn ac14_a_set_cookie_sent_back_with_cookie_jar_origin() {
    let srv = set_server(&["sid=abc; Path=/"]);
    let (a, b) = (get(&srv.base, "/set"), get(&srv.base, "/me"));
    let fx = open(&jar_ws(vec![a.clone(), b.clone()]), opts(&store())).await;
    let _ = fx.ok(a.id).await;
    let (_, sent, _) = fx.ok(b.id).await;
    assert_eq!(srv.last().header("cookie").as_deref(), Some("sid=abc"));
    let h = sent_header(&sent, "cookie");
    assert_eq!(h.value, "sid=abc");
    assert_eq!(h.origin.kind, HeaderOriginKind::CookieJar);
}

#[tokio::test]
async fn ac14_b_cookie_from_redirect_applies_to_next_hop() {
    let srv = serve(|h| match h.path() {
        "/login" => Reply::new(302, "")
            .header("Set-Cookie", "s=1; Path=/")
            .header("Location", "/home"),
        _ => Reply::ok(),
    });
    let r = get(&srv.base, "/login");
    let fx = open(&jar_ws(vec![r.clone()]), opts(&store())).await;
    let _ = fx.ok(r.id).await;
    let home = srv
        .hits()
        .into_iter()
        .find(|h| h.path() == "/home")
        .unwrap();
    assert_eq!(home.header("cookie").as_deref(), Some("s=1"));
}

#[tokio::test]
async fn ac14_c_path_secure_max_age_and_expires_rules() {
    let srv = set_server(&[
        "p=1; Path=/api",
        "sec=1; Secure; Path=/",
        "gone=1; Path=/",
        "old=1; Path=/; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
    ]);
    let set = get(&srv.base, "/set");
    let api = get(&srv.base, "/api/x");
    let other = get(&srv.base, "/other");
    let fx = open(
        &jar_ws(vec![set.clone(), api.clone(), other.clone()]),
        opts(&store()),
    )
    .await;
    send_url(&fx, &[set.id, api.id]).await;
    let c = srv.last().header("cookie").unwrap_or_default();
    assert!(c.contains("p=1"), "{c}");
    assert!(!c.contains("sec=1"), "Secure over http: {c}");
    assert!(!c.contains("old=1"), "expired: {c}");
    assert!(c.contains("gone=1"), "{c}");
    let _ = fx.ok(other.id).await;
    let c = srv.last().header("cookie").unwrap_or_default();
    assert!(!c.contains("p=1"), "Path=/api not for /other: {c}");

    // Max-Age=0 removes an existing cookie.
    let srv2 = serve(|h| match h.path() {
        "/set" => Reply::ok().header("Set-Cookie", "gone=1; Path=/"),
        "/del" => Reply::ok().header("Set-Cookie", "gone=1; Path=/; Max-Age=0"),
        _ => Reply::ok(),
    });
    let (s, d, m) = (
        get(&srv2.base, "/set"),
        get(&srv2.base, "/del"),
        get(&srv2.base, "/me"),
    );
    let fx = open(
        &jar_ws(vec![s.clone(), d.clone(), m.clone()]),
        opts(&store()),
    )
    .await;
    send_url(&fx, &[s.id, d.id, m.id]).await;
    assert_eq!(srv2.last().header("cookie"), None);
}

#[tokio::test]
async fn ac14_d_user_cookie_header_wins_but_set_cookie_still_stored() {
    let srv = set_server(&["sid=abc; Path=/"]);
    let set = get(&srv.base, "/set");
    let mine = with_headers(get(&srv.base, "/mine"), &[("Cookie", "x=1")]);
    let fx = open(&jar_ws(vec![set.clone(), mine.clone()]), opts(&store())).await;
    let _ = fx.ok(set.id).await;
    let (_, sent, _) = fx.ok(mine.id).await;
    assert_eq!(srv.last().header_all("cookie"), ["x=1"]);
    assert_eq!(sent_values(&sent, "cookie"), ["x=1"]);
    assert_eq!(origin_kind(&sent, "cookie"), HeaderOriginKind::Request);

    // Set-Cookie of a request with a user Cookie header is still stored.
    let srv2 = set_server(&["late=2; Path=/"]);
    let s2 = with_headers(get(&srv2.base, "/set"), &[("Cookie", "x=1")]);
    let p2 = get(&srv2.base, "/plain");
    let fx = open(&jar_ws(vec![s2.clone(), p2.clone()]), opts(&store())).await;
    send_url(&fx, &[s2.id, p2.id]).await;
    assert_eq!(srv2.last().header("cookie").as_deref(), Some("late=2"));
}

#[tokio::test]
async fn ac14_e_console_masks_jar_cookie_and_set_cookie() {
    let srv = set_server(&["sid=jarvalue1; Path=/"]);
    let (a, b) = (get(&srv.base, "/set"), get(&srv.base, "/me"));
    let fx = open(&jar_ws(vec![a.clone(), b.clone()]), opts(&store())).await;
    send_url(&fx, &[a.id, b.id]).await;
    let d = dump(&console(&fx.engine));
    assert!(!d.contains("jarvalue1"), "{d}");
    let e = console_of(&fx.engine, b.id);
    assert_eq!(console_header(&e, "cookie"), "***");
    let set = console_of(&fx.engine, a.id);
    let resp = set.response.expect("response");
    let sc = resp
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .unwrap();
    assert_eq!(sc.1, "***");
}

#[test]
fn ac14_f_cookie_jar_domain_rules_without_dns() {
    let jar = CookieJar::new();
    jar.store(
        &"http://example.com/".parse().unwrap(),
        &[
            "d=1; Domain=example.com; Path=/".to_string(),
            "h=1; Path=/".to_string(),
        ],
    );
    let sub = jar
        .header_value(&"http://a.example.com/".parse().unwrap())
        .unwrap_or_default();
    assert!(sub.contains("d=1"), "{sub}");
    assert!(!sub.contains("h=1"), "host-only not for subdomain: {sub}");
    let host = jar
        .header_value(&"http://example.com/".parse().unwrap())
        .unwrap_or_default();
    assert!(host.contains("d=1") && host.contains("h=1"), "{host}");

    let ip = CookieJar::new();
    ip.store(
        &"http://10.1.2.3/".parse().unwrap(),
        &["i=1; Domain=10.1.2.3; Path=/".to_string()],
    );
    let rows = ip.list();
    assert!(
        rows.iter().all(|r| r.host_only),
        "Domain on an IP ignored: {rows:?}"
    );
    assert_eq!(ip.header_value(&"http://10.1.2.4/".parse().unwrap()), None);
}

// ---------------------------------------------------------------- AC-15

fn data_opts(data: &Path) -> SharedOptions {
    let st = store();
    SharedOptions {
        data_dir: Some(data.to_path_buf()),
        ..opts(&st)
    }
}

fn row(domain: &str, name: &str, value: &str) -> CookieRow {
    CookieRow {
        domain: domain.into(),
        path: "/".into(),
        name: name.into(),
        value: value.into(),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        host_only: true,
        persistent: false,
    }
}

fn two_cookie_server() -> Server {
    set_server(&[
        "sid=sessval1; Path=/; HttpOnly; SameSite=Lax",
        "sid2=persval2; Path=/; Max-Age=3600",
    ])
}

#[tokio::test]
async fn ac15_a_cookies_list_snapshot_fields() {
    let srv = two_cookie_server();
    let a = get(&srv.base, "/set");
    let fx = open(&jar_ws(vec![a.clone()]), opts(&store())).await;
    let _ = fx.ok(a.id).await;
    let snap = fx.engine.cookies_list().await.unwrap();
    let find = |n: &str| snap.cookies.iter().find(|c| c.name == n).cloned().unwrap();
    let sid = find("sid");
    assert!(!sid.persistent && sid.expires.is_none());
    assert_eq!(sid.domain, "127.0.0.1");
    assert_eq!(sid.path, "/");
    assert!(sid.http_only && !sid.secure);
    assert!(
        sid.same_site
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("lax"))
    );
    let sid2 = find("sid2");
    assert!(sid2.persistent);
    let exp = sid2.expires.expect("expires");
    assert!(
        exp.contains('T') && (exp.ends_with('Z') || exp.contains('+')),
        "RFC 3339: {exp}"
    );
}

#[tokio::test]
async fn ac15_b_c_persistent_cookies_saved_under_data_dir_and_reloaded() {
    let data = tempfile::tempdir().unwrap();
    let srv = two_cookie_server();
    let (a, b) = (get(&srv.base, "/set"), get(&srv.base, "/me"));
    let ws = jar_ws(vec![a.clone(), b.clone()]);
    let fx = open(&ws, data_opts(data.path())).await;
    let _ = fx.ok(a.id).await;
    let file = data.path().join("cookies").join(format!("{}.json", ws.id));
    let t = text(&file);
    assert!(t.contains("persval2") && !t.contains("sessval1"), "{t}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert!(grep_tree(fx.root(), "persval2").is_empty());
    assert!(grep_tree(fx.root(), "sessval1").is_empty());

    let again = engine_opts(data_opts(data.path()));
    again.open_workspace(fx.root()).await.unwrap();
    let _ = completed(
        again
            .execute(b.id, Default::default(), never())
            .await
            .unwrap(),
    );
    let c = srv.last().header("cookie").unwrap_or_default();
    assert!(c.contains("sid2=persval2"), "{c}");
    assert!(!c.contains("sessval1"), "{c}");
}

#[tokio::test]
async fn ac15_d_cookie_set_delete_clear() {
    let srv = serve_ok();
    let me = get(&srv.base, "/me");
    let fx = open(&jar_ws(vec![me.clone()]), opts(&store())).await;
    let rev = fx.engine.cookies_list().await.unwrap().revision;
    let snap = fx
        .engine
        .cookie_set(row("127.0.0.1", "a", "1"), rev)
        .await
        .unwrap();
    let _ = fx.ok(me.id).await;
    assert!(
        srv.last()
            .header("cookie")
            .unwrap_or_default()
            .contains("a=1")
    );
    let snap = fx
        .engine
        .cookie_delete("127.0.0.1".into(), "/".into(), "a".into(), snap.revision)
        .await
        .unwrap();
    let _ = fx.ok(me.id).await;
    assert_eq!(srv.last().header("cookie"), None);

    let snap = fx
        .engine
        .cookie_set(row("127.0.0.1", "b", "2"), snap.revision)
        .await
        .unwrap();
    let snap = fx
        .engine
        .cookie_set(row("example.com", "c", "3"), snap.revision)
        .await
        .unwrap();
    let snap = fx
        .engine
        .cookies_clear(Some("127.0.0.1".into()), snap.revision)
        .await
        .unwrap();
    let names: Vec<&str> = snap.cookies.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["c"]);
    let snap = fx.engine.cookies_clear(None, snap.revision).await.unwrap();
    assert!(snap.cookies.is_empty());
}

#[tokio::test]
async fn ac15_e_stale_revision_leaves_jar_unchanged() {
    let fx = open(&jar_ws(vec![]), opts(&store())).await;
    let rev = fx.engine.cookies_list().await.unwrap().revision;
    let snap = fx
        .engine
        .cookie_set(row("127.0.0.1", "a", "1"), rev)
        .await
        .unwrap();
    for r in [
        err_code(fx.engine.cookie_set(row("127.0.0.1", "z", "9"), rev).await),
        err_code(
            fx.engine
                .cookie_delete("127.0.0.1".into(), "/".into(), "a".into(), rev)
                .await,
        ),
        err_code(fx.engine.cookies_clear(None, rev).await),
    ] {
        assert_eq!(r, "cookies.stale_revision");
    }
    assert_eq!(fx.engine.cookies_list().await.unwrap(), snap);
}

async fn next_cookie_event(rx: &mut tokio::sync::broadcast::Receiver<EngineEvent>) -> u64 {
    loop {
        let e = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("no CookiesChanged event")
            .unwrap();
        if let EngineEvent::CookiesChanged { revision } = e {
            return revision;
        }
    }
}

#[tokio::test]
async fn ac15_f_every_change_bumps_revision_and_emits_event() {
    let srv = set_server(&["sid=1; Path=/"]);
    let set = get(&srv.base, "/set");
    let fx = open(&jar_ws(vec![set.clone()]), opts(&store())).await;
    let mut rx = fx.engine.subscribe_events();
    let r0 = fx.engine.cookies_list().await.unwrap().revision;
    let _ = fx.ok(set.id).await;
    assert_eq!(next_cookie_event(&mut rx).await, r0 + 1);
    let snap = fx
        .engine
        .cookie_set(row("127.0.0.1", "a", "1"), r0 + 1)
        .await
        .unwrap();
    assert_eq!(snap.revision, r0 + 2);
    assert_eq!(next_cookie_event(&mut rx).await, r0 + 2);
    let snap = fx
        .engine
        .cookie_delete("127.0.0.1".into(), "/".into(), "a".into(), snap.revision)
        .await
        .unwrap();
    assert_eq!(next_cookie_event(&mut rx).await, snap.revision);
    let snap = fx.engine.cookies_clear(None, snap.revision).await.unwrap();
    assert_eq!(snap.revision, r0 + 4);
    assert_eq!(next_cookie_event(&mut rx).await, r0 + 4);
}

#[tokio::test]
async fn ac15_g_no_data_dir_keeps_jar_in_memory() {
    let srv = two_cookie_server();
    let (a, b) = (get(&srv.base, "/set"), get(&srv.base, "/me"));
    let fx = open(&jar_ws(vec![a.clone(), b.clone()]), opts(&store())).await;
    send_url(&fx, &[a.id, b.id]).await;
    assert!(
        srv.last()
            .header("cookie")
            .unwrap_or_default()
            .contains("sid2=persval2")
    );
    assert!(grep_tree(fx.root(), "persval2").is_empty());
    assert!(!fx.path("cookies").exists());
}

#[tokio::test]
async fn ac11_c_engine_cookies_import_export_json() {
    let srv = two_cookie_server();
    let (a, b) = (get(&srv.base, "/set"), get(&srv.base, "/me"));
    let ws = jar_ws(vec![a.clone(), b.clone()]);
    let fx = open(&ws, opts(&store())).await;
    let _ = fx.ok(a.id).await;
    let json = fx.engine.cookies_export_json().unwrap();
    assert!(
        json.contains("persval2") && !json.contains("sessval1"),
        "{json}"
    );
    let other = open(&ws, opts(&store())).await;
    other.engine.cookies_import_json(json).unwrap();
    let _ = other.ok(b.id).await;
    assert!(
        srv.last()
            .header("cookie")
            .unwrap_or_default()
            .contains("sid2=persval2")
    );
    assert_eq!(
        err_code(other.engine.cookies_import_json("{not json".into())),
        "cookies.invalid_file"
    );
}
