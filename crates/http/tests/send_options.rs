//! AC-07 (redirects), AC-08 (TLS verify, ALPN h2, client certs), AC-09 (HTTP/SOCKS5 proxies).
//! Local servers only (AR-101).

mod common;

use common::{
    OK_EMPTY, ProxyLog, client_auth, h2_server, http_proxy, ok_with, redirect, resolved,
    route_server, scripted_server, socks5_proxy, split_head, tls_acceptor, tls_server,
};
use sendrook_http::{HttpError, Outcome, SendOptions, send};
use sendrook_model::{
    ClientCert, HttpVersion, RawLang, Redirect, ResolvedBody, ResolvedRequest, Response,
    ResponseBody,
};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

async fn try_send(req: &ResolvedRequest) -> Result<Response, HttpError> {
    match send(req, &SendOptions::default(), CancellationToken::new()).await? {
        Outcome::Completed { response, .. } => Ok(response),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(req: &ResolvedRequest) -> Response {
    try_send(req)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

async fn error_code(req: &ResolvedRequest) -> &'static str {
    match try_send(req).await {
        Err(e) => e.code(),
        Ok(r) => panic!("expected an error, got status {}", r.status),
    }
}

fn body_text(response: &Response) -> String {
    match &response.body {
        ResponseBody::Memory(bytes) => String::from_utf8(bytes.clone()).unwrap(),
        ResponseBody::File(path) => panic!("unexpected spill to {}", path.display()),
    }
}

/// Header values named `name` (case-insensitive) in raw captured request bytes.
fn header_values(raw: &[u8], name: &str) -> Vec<String> {
    let (_, lines) = split_head(raw);
    lines
        .iter()
        .filter_map(|l| l.split_once(':'))
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_owned())
        .collect()
}

fn request_body(raw: &[u8]) -> &[u8] {
    let start = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    &raw[start..]
}

// ---------------------------------------------------------------- AC-07

#[tokio::test(flavor = "multi_thread")]
async fn ac07_follows_302_and_lists_each_hop() {
    let (addr, _) = route_server(|_, path| match path {
        "/start" => redirect(302, "/final"),
        _ => ok_with("done"),
    })
    .await;
    let start = format!("http://{addr}/start");
    let response = completed(&resolved("GET", &start)).await;
    assert_eq!(response.status, 200);
    assert_eq!(body_text(&response), "done");
    assert_eq!(response.url, format!("http://{addr}/final"));
    assert_eq!(
        response.redirects,
        [Redirect {
            url: start,
            status: 302
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_follow_off_returns_the_redirect() {
    let (addr, recorded) = route_server(|_, path| match path {
        "/start" => redirect(302, "/final"),
        _ => ok_with("done"),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/start"));
    req.settings.follow_redirects = false;
    let response = completed(&req).await;
    assert_eq!(response.status, 302);
    assert!(response.redirects.is_empty());
    assert_eq!(recorded.lock().unwrap().len(), 1, "no second request");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_too_many_redirects() {
    let (addr, _) = route_server(|_, path| match path {
        "/r1" => redirect(302, "/r2"),
        "/r2" => redirect(302, "/r3"),
        "/r3" => redirect(302, "/done"),
        _ => ok_with("done"),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/r1"));
    req.settings.max_redirects = 2;
    assert_eq!(error_code(&req).await, "http.too_many_redirects");
}

/// Sends `method` with a text body to `/a`, which answers `status` → `/b`; returns the
/// second request's raw bytes.
async fn second_hop(method: &str, status: u16) -> Vec<u8> {
    let (addr, recorded) = route_server(move |_, path| match path {
        "/a" => redirect(status, "/b"),
        _ => OK_EMPTY.to_vec(),
    })
    .await;
    let mut req = resolved(method, &format!("http://{addr}/a"));
    req.body = ResolvedBody::Raw {
        lang: RawLang::Text,
        text: "payload".into(),
    };
    let response = completed(&req).await;
    assert_eq!(response.status, 200, "{method} + {status}");
    let requests = recorded.lock().unwrap().clone();
    assert_eq!(requests.len(), 2, "{method} + {status}");
    requests[1].clone()
}

fn assert_get_without_body(raw: &[u8], case: &str) {
    let (request_line, _) = split_head(raw);
    assert_eq!(request_line, "GET /b HTTP/1.1", "{case}");
    assert!(request_body(raw).is_empty(), "{case}");
    assert!(header_values(raw, "content-length").is_empty(), "{case}");
    assert!(header_values(raw, "content-type").is_empty(), "{case}");
}

fn assert_kept(raw: &[u8], method: &str, case: &str) {
    let (request_line, _) = split_head(raw);
    assert_eq!(request_line, format!("{method} /b HTTP/1.1"), "{case}");
    assert_eq!(request_body(raw), b"payload", "{case}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_post_301_302_303_become_get_without_body() {
    for status in [301, 302, 303] {
        let raw = second_hop("POST", status).await;
        assert_get_without_body(&raw, &format!("POST + {status}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_put_302_stays_put() {
    let raw = second_hop("PUT", 302).await;
    assert_kept(&raw, "PUT", "PUT + 302");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_head_303_stays_head() {
    let (addr, recorded) = route_server(|_, path| match path {
        "/a" => redirect(303, "/b"),
        _ => OK_EMPTY.to_vec(),
    })
    .await;
    let response = completed(&resolved("HEAD", &format!("http://{addr}/a"))).await;
    assert_eq!(response.status, 200);
    let (request_line, _) = split_head(&recorded.lock().unwrap()[1]);
    assert_eq!(request_line, "HEAD /b HTTP/1.1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_307_308_keep_method_and_body() {
    for status in [307, 308] {
        let raw = second_hop("POST", status).await;
        assert_kept(&raw, "POST", &format!("POST + {status}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_cross_origin_redirect_drops_credentials_and_recomputes_host() {
    let (target, target_log) = route_server(|_, _| ok_with("landed")).await;
    let location = format!("http://{target}/land");
    let (origin, _) = route_server(move |_, _| redirect(302, &location)).await;

    let mut req = resolved("GET", &format!("http://{origin}/start"));
    req.headers = common::pairs(&[
        ("Authorization", "Bearer secret"),
        ("Cookie", "session=1"),
        ("Proxy-Authorization", "Basic abc"),
    ]);
    let response = completed(&req).await;
    assert_eq!(body_text(&response), "landed");

    let raw = target_log.lock().unwrap()[0].clone();
    for name in ["authorization", "cookie", "proxy-authorization"] {
        assert!(
            header_values(&raw, name).is_empty(),
            "{name} leaked cross-origin"
        );
    }
    assert_eq!(header_values(&raw, "host"), [target.to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_same_origin_redirect_keeps_authorization() {
    let (addr, recorded) = route_server(|_, path| match path {
        "/start" => redirect(302, "/next"),
        _ => OK_EMPTY.to_vec(),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/start"));
    req.headers = common::pairs(&[("Authorization", "Bearer secret")]);
    completed(&req).await;
    let raw = recorded.lock().unwrap()[1].clone();
    assert_eq!(header_values(&raw, "authorization"), ["Bearer secret"]);
}

// ---------------------------------------------------------------- AC-08

#[tokio::test(flavor = "multi_thread")]
async fn ac08_self_signed_cert_fails_verification() {
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), OK_EMPTY).await;
    let req = resolved("GET", &format!("https://{addr}/"));
    assert_eq!(error_code(&req).await, "http.tls");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_verify_off_succeeds_and_times_tls() {
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), &ok_with("secure")).await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    let response = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(body_text(&response), "secure");
    assert_eq!(response.version, HttpVersion::Http11);
    assert!(response.timing.tls > 0, "timing: {:?}", response.timing);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_alpn_h2_uses_http2() {
    let addr = h2_server().await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    let response = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.version, HttpVersion::Http2);
    assert_eq!(body_text(&response), "h2 ok");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_client_certificate_is_presented() {
    let auth = client_auth();
    let dir = tempfile::tempdir().unwrap();
    let cert_path = dir.path().join("client.crt");
    let key_path = dir.path().join("client.key");
    std::fs::write(&cert_path, &auth.cert_pem).unwrap();
    std::fs::write(&key_path, &auth.key_pem).unwrap();
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], Some(auth.ca)), OK_EMPTY).await;

    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    req.settings.client_cert = Some(ClientCert {
        cert_path: cert_path.to_string_lossy().into_owned(),
        key_path: key_path.to_string_lossy().into_owned(),
    });
    assert_eq!(completed(&req).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_missing_client_certificate_is_tls_error() {
    let auth = client_auth();
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], Some(auth.ca)), OK_EMPTY).await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    assert_eq!(error_code(&req).await, "http.tls");
}

// ---------------------------------------------------------------- AC-09

fn assert_one_connection(log: &ProxyLog) {
    assert_eq!(log.connections(), 1, "proxy connections");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_http_target_goes_through_http_proxy_in_absolute_form() {
    let target = scripted_server(&ok_with("via proxy"), Duration::ZERO).await;
    let (proxy, log) = http_proxy().await;
    let mut req = resolved("GET", &format!("http://{target}/path?x=1"));
    req.settings.proxy = Some(format!("http://{proxy}"));
    let response = completed(&req).await;
    assert_eq!(body_text(&response), "via proxy");
    assert_eq!(
        log.first_lines(),
        [format!("GET http://{target}/path?x=1 HTTP/1.1")]
    );
    assert_one_connection(&log);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_https_target_goes_through_connect_tunnel() {
    let target = tls_server(tls_acceptor(&[b"http/1.1"], None), &ok_with("tunnelled")).await;
    let (proxy, log) = http_proxy().await;
    let mut req = resolved("GET", &format!("https://{target}/"));
    req.settings.verify_tls = false;
    req.settings.proxy = Some(format!("http://{proxy}"));
    let response = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(body_text(&response), "tunnelled");
    let lines = log.first_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("CONNECT {target} ")),
        "{lines:?}"
    );
    assert_one_connection(&log);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_http_target_goes_through_socks5() {
    let target = scripted_server(&ok_with("via socks"), Duration::ZERO).await;
    let (proxy, log) = socks5_proxy().await;
    let mut req = resolved("GET", &format!("http://{target}/"));
    req.settings.proxy = Some(format!("socks5://{proxy}"));
    let response = completed(&req).await;
    assert_eq!(body_text(&response), "via socks");
    assert_one_connection(&log);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_unreachable_proxy_is_proxy_error() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let target = scripted_server(OK_EMPTY, Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{target}/"));
    req.settings.proxy = Some(format!("http://{closed}"));
    assert_eq!(error_code(&req).await, "http.proxy");
}
