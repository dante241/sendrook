//! Cookie jar on every hop (M3B T7, AC-14): `Set-Cookie` stored per hop (3xx included)
//! before the redirect is followed, `Cookie` row with origin `cookie_jar` on the wire,
//! user `Cookie` header wins; `CookieJar` matching rules on fake URLs (no DNS).
//! Local servers only (AR-101).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use sendrook_http::{CookieJar, Outcome, SendOptions, send};
use sendrook_model::{
    HeaderOrigin, HeaderOriginKind, RequestSettings, ResolvedBody, ResolvedHeader, ResolvedRequest,
    Response, SentRequest, WireAuth,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

// ---------------------------------------------------------------- local server

/// One request as the server received it: path + query and headers.
#[derive(Debug, Clone)]
struct Req {
    target: String,
    headers: Vec<(String, String)>,
}

impl Req {
    fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

type Log = Arc<Mutex<Vec<Req>>>;

/// Serves any number of connections, one request each: `handler(path)` gives the raw
/// response.
async fn serve<F>(handler: F) -> (SocketAddr, Log)
where
    F: Fn(&str) -> Vec<u8> + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log: Log = Arc::default();
    let seen = log.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let Some(req) = read_request(&mut stream).await else {
                continue;
            };
            seen.lock().unwrap().push(req.clone());
            let path = req.target.split('?').next().unwrap_or_default();
            let _ = stream.write_all(&handler(path)).await;
            let _ = stream.shutdown().await;
        }
    });
    (addr, log)
}

/// Reads one request head (the tests send no bodies).
async fn read_request(stream: &mut tokio::net::TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let target = lines.next()?.split(' ').nth(1)?.to_owned();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_owned(), v.trim().to_owned()))
        .collect();
    Some(Req { target, headers })
}

fn reply(status: u16, headers: &[(&str, &str)]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} X\r\n");
    for (n, v) in headers {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    out.push_str("Content-Length: 0\r\nConnection: close\r\n\r\n");
    out.into_bytes()
}

// ---------------------------------------------------------------- client helpers

fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: Vec::new(),
        headers: Vec::new(),
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

async fn send_with(req: &ResolvedRequest, jar: &Arc<CookieJar>) -> (Response, SentRequest) {
    let opts = SendOptions {
        cookies: Some(jar.clone()),
        ..SendOptions::default()
    };
    match send(req, &opts, CancellationToken::new()).await {
        Ok(Outcome::Completed { response, sent }) => (response, sent),
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

async fn get(url: &str, jar: &Arc<CookieJar>) -> (Response, SentRequest) {
    send_with(&resolved("GET", url), jar).await
}

/// `name=value` pairs of a `Cookie` header value, sorted.
fn pairs(value: &str) -> Vec<String> {
    let mut out: Vec<String> = value
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    out.sort();
    out
}

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

fn store(jar: &CookieJar, at: &str, set_cookie: &str) {
    jar.store(&url(at), &[set_cookie.to_owned()]);
}

fn cookie_for(jar: &CookieJar, at: &str) -> Vec<String> {
    jar.header_value(&url(at))
        .map(|v| pairs(&v))
        .unwrap_or_default()
}

// ---------------------------------------------------------------- AC-14 over the wire

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_set_cookie_sent_on_next_request_with_cookie_jar_origin() {
    let (addr, log) = serve(|path| match path {
        "/login" => reply(200, &[("Set-Cookie", "sid=abc; Path=/")]),
        _ => reply(200, &[]),
    })
    .await;
    let jar = Arc::new(CookieJar::new());
    let (first, _) = get(&format!("http://{addr}/login"), &jar).await;
    assert_eq!(first.status, 200);

    let (_, sent) = get(&format!("http://{addr}/next"), &jar).await;
    let seen = log.lock().unwrap().clone();
    assert!(seen[0].all("cookie").is_empty());
    assert_eq!(seen[1].all("cookie"), ["sid=abc"]);
    let rows: Vec<_> = sent
        .headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("cookie"))
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Cookie");
    assert_eq!(rows[0].value, "sid=abc");
    assert_eq!(rows[0].origin, HeaderOrigin::cookie_jar());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_cookie_from_302_is_sent_on_the_next_hop() {
    let (addr, log) = serve(|path| match path {
        "/start" => reply(302, &[("Location", "/next"), ("Set-Cookie", "s=1")]),
        _ => reply(200, &[]),
    })
    .await;
    let jar = Arc::new(CookieJar::new());
    let (response, sent) = get(&format!("http://{addr}/start"), &jar).await;
    assert_eq!(response.status, 200);
    let seen = log.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].all("cookie"), ["s=1"]);
    assert!(
        sent.headers
            .iter()
            .any(|h| h.value == "s=1" && h.origin == HeaderOrigin::cookie_jar())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_path_scoped_cookie_only_sent_under_its_path() {
    let (addr, log) = serve(|path| match path {
        "/api/login" => reply(200, &[("Set-Cookie", "a=1; Path=/api")]),
        _ => reply(200, &[]),
    })
    .await;
    let jar = Arc::new(CookieJar::new());
    get(&format!("http://{addr}/api/login"), &jar).await;
    get(&format!("http://{addr}/other"), &jar).await;
    get(&format!("http://{addr}/api/x"), &jar).await;
    let seen = log.lock().unwrap().clone();
    assert!(seen[1].all("cookie").is_empty(), "Path=/api sent to /other");
    assert_eq!(seen[2].all("cookie"), ["a=1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_max_age_zero_removes_cookie_over_the_wire() {
    let (addr, log) = serve(|path| match path {
        "/set" => reply(200, &[("Set-Cookie", "sid=abc; Path=/")]),
        "/logout" => reply(200, &[("Set-Cookie", "sid=abc; Path=/; Max-Age=0")]),
        _ => reply(200, &[]),
    })
    .await;
    let jar = Arc::new(CookieJar::new());
    get(&format!("http://{addr}/set"), &jar).await;
    get(&format!("http://{addr}/logout"), &jar).await;
    get(&format!("http://{addr}/after"), &jar).await;
    let seen = log.lock().unwrap().clone();
    assert_eq!(seen[1].all("cookie"), ["sid=abc"]);
    assert!(
        seen[2].all("cookie").is_empty(),
        "Max-Age=0 kept the cookie"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_user_cookie_header_wins_but_set_cookie_is_still_stored() {
    let (addr, log) = serve(|path| match path {
        "/mine" => reply(200, &[("Set-Cookie", "y=2; Path=/")]),
        _ => reply(200, &[]),
    })
    .await;
    let jar = Arc::new(CookieJar::new());
    store(&jar, &format!("http://{addr}/"), "sid=abc; Path=/");

    let mut req = resolved("GET", &format!("http://{addr}/mine"));
    req.headers = vec![ResolvedHeader {
        name: "cookie".into(),
        value: "x=1".into(),
        origin: HeaderOrigin {
            kind: HeaderOriginKind::Request,
            id: None,
            name: None,
        },
    }];
    let (_, sent) = send_with(&req, &jar).await;
    let seen = log.lock().unwrap().clone();
    assert_eq!(seen[0].all("cookie"), ["x=1"], "only the user's Cookie");
    assert!(
        sent.headers
            .iter()
            .all(|h| h.origin != HeaderOrigin::cookie_jar()),
        "no jar row when the user sets Cookie"
    );

    get(&format!("http://{addr}/later"), &jar).await;
    let later = log.lock().unwrap()[1].clone();
    assert_eq!(pairs(&later.all("cookie").join("; ")), ["sid=abc", "y=2"]);
}

// ---------------------------------------------------------------- AC-14.c/f jar rules

#[test]
fn ac14_c_secure_cookie_never_sent_over_http() {
    let jar = CookieJar::new();
    store(&jar, "https://example.com/", "t=1; Secure; Path=/");
    assert_eq!(cookie_for(&jar, "https://example.com/"), ["t=1"]);
    assert!(cookie_for(&jar, "http://example.com/").is_empty());
}

#[test]
fn ac14_c_max_age_zero_deletes_and_past_expires_is_not_sent() {
    let jar = CookieJar::new();
    store(&jar, "http://example.com/", "sid=abc; Path=/");
    assert_eq!(cookie_for(&jar, "http://example.com/"), ["sid=abc"]);
    store(&jar, "http://example.com/", "sid=abc; Path=/; Max-Age=0");
    assert!(cookie_for(&jar, "http://example.com/").is_empty());

    store(
        &jar,
        "http://example.com/",
        "old=1; Path=/; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
    );
    assert!(cookie_for(&jar, "http://example.com/").is_empty());
}

#[test]
fn ac14_c_path_attribute_scopes_cookie() {
    let jar = CookieJar::new();
    store(&jar, "http://example.com/api/login", "a=1; Path=/api");
    assert_eq!(cookie_for(&jar, "http://example.com/api"), ["a=1"]);
    assert_eq!(cookie_for(&jar, "http://example.com/api/x"), ["a=1"]);
    assert!(cookie_for(&jar, "http://example.com/other").is_empty());
}

#[test]
fn ac14_f_domain_cookie_sent_to_subdomain() {
    let jar = CookieJar::new();
    store(
        &jar,
        "http://example.com/",
        "d=1; Domain=example.com; Path=/",
    );
    assert_eq!(cookie_for(&jar, "http://a.example.com/"), ["d=1"]);
    assert_eq!(cookie_for(&jar, "http://example.com/"), ["d=1"]);
    assert!(cookie_for(&jar, "http://example.org/").is_empty());
}

#[test]
fn ac14_f_host_only_cookie_not_sent_to_subdomain() {
    let jar = CookieJar::new();
    store(&jar, "http://example.com/", "h=1; Path=/");
    assert_eq!(cookie_for(&jar, "http://example.com/"), ["h=1"]);
    assert!(cookie_for(&jar, "http://a.example.com/").is_empty());
}

#[test]
fn ac14_f_domain_suffix_ignored_on_ip_hosts() {
    let jar = CookieJar::new();
    store(&jar, "http://127.0.0.1/", "ip=1; Domain=127.0.0.1; Path=/");
    assert_eq!(cookie_for(&jar, "http://127.0.0.1/"), ["ip=1"]);
    store(&jar, "http://127.0.0.1/", "sfx=1; Domain=0.0.1; Path=/");
    assert!(cookie_for(&jar, "http://10.0.0.1/").is_empty());
}

#[test]
fn ac14_f_ip_host_cookie_is_host_only_and_foreign_domain_is_rejected() {
    let jar = CookieJar::new();
    store(&jar, "http://10.1.2.3/", "own=1; Domain=10.1.2.3; Path=/");
    store(
        &jar,
        "http://10.1.2.3/",
        "other=1; Domain=example.com; Path=/",
    );
    store(&jar, "http://10.1.2.3/", "sfx=1; Domain=2.3; Path=/");
    let rows = jar.list();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].host_only && rows[0].name == "own", "{rows:?}");
    assert_eq!(cookie_for(&jar, "http://10.1.2.3/"), ["own=1"]);
    assert!(cookie_for(&jar, "http://example.com/").is_empty());

    let v6 = CookieJar::new();
    store(&v6, "http://[::1]/", "six=1; Domain=::1; Path=/");
    assert_eq!(cookie_for(&v6, "http://[::1]/"), ["six=1"]);
    assert!(v6.list().iter().all(|r| r.host_only));
}
