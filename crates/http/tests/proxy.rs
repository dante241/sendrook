//! Proxy routing (AC-17): resolver modes (Off/Env/Manual/Pac), NO_PROXY matching, PAC
//! failover and errors, per-hop routes, `settings.proxy` override, proxy Basic auth, Debug
//! masking. Local servers only (AR-101); the real OS proxy (System mode) is [manual].

use crate::common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{
    OK_EMPTY, ProxyLog, Recorded, header_lines, http_proxy, ok_with, read_request, redirect,
    resolved, route_server, socks5_proxy, split_head, tls_acceptor, tls_server,
};
use sendrook_http::{
    HttpError, Outcome, ProxyConfig, ProxyResolver, ProxyRoute, SendOptions, no_proxy_matches,
    resolver, send,
};
use sendrook_model::{ProxyMode, ResolvedRequest, Response, ResponseBody};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;
use url::Url;

// ---------------------------------------------------------------- helpers

async fn try_send(req: &ResolvedRequest, options: &SendOptions) -> Result<Response, HttpError> {
    match send(req, options, CancellationToken::new()).await? {
        Outcome::Completed { response, .. } => Ok(response),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(req: &ResolvedRequest, options: &SendOptions) -> Response {
    try_send(req, options)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

async fn failed(req: &ResolvedRequest, options: &SendOptions) -> HttpError {
    match try_send(req, options).await {
        Err(e) => e,
        Ok(r) => panic!("expected an error, got status {}", r.status),
    }
}

fn body_text(response: &Response) -> String {
    match &response.body {
        ResponseBody::Memory(bytes) => String::from_utf8(bytes.clone()).unwrap(),
        ResponseBody::File(path) => panic!("unexpected spill to {}", path.display()),
    }
}

fn with_resolver(resolver: Arc<dyn ProxyResolver>) -> SendOptions {
    SendOptions {
        proxy: Some(resolver),
        ..SendOptions::default()
    }
}

fn manual(proxy_url: &str, no_proxy: &str) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Manual,
        proxy_url: Some(proxy_url.to_owned()),
        no_proxy: no_proxy.to_owned(),
        ..ProxyConfig::default()
    }
}

fn pac(pac_url: &str) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Pac,
        pac_url: Some(pac_url.to_owned()),
        ..ProxyConfig::default()
    }
}

fn env(vars: &[(&str, &str)]) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Env,
        env: Some(
            vars.iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<HashMap<_, _>>(),
        ),
        ..ProxyConfig::default()
    }
}

/// Routes as `DIRECT` / `http host:port` / `socks5 host:port` (URL normalisation aside).
fn shown(routes: &[ProxyRoute]) -> Vec<String> {
    routes
        .iter()
        .map(|route| match route {
            ProxyRoute::Direct => "DIRECT".to_owned(),
            ProxyRoute::Http(url) => format!(
                "http {}:{}",
                url.host_str().unwrap_or_default(),
                url.port_or_known_default().unwrap_or_default()
            ),
            ProxyRoute::Socks5(url) => format!(
                "socks5 {}:{}",
                url.host_str().unwrap_or_default(),
                url.port_or_known_default().unwrap_or_default()
            ),
        })
        .collect()
}

async fn routes_for(cfg: ProxyConfig, url: &str) -> Vec<String> {
    let resolver = resolver(cfg);
    let url = Url::parse(url).unwrap();
    match resolver.route(&url).await {
        Ok(routes) => shown(&routes),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

async fn route_error(cfg: ProxyConfig, url: &str) -> HttpError {
    let resolver = resolver(cfg);
    let url = Url::parse(url).unwrap();
    match resolver.route(&url).await {
        Ok(routes) => panic!("expected an error, got {routes:?}"),
        Err(e) => e,
    }
}

/// A port nothing listens on.
async fn closed_port() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    addr
}

/// A target answering `200 ok` to every request, recording each one.
async fn target() -> (SocketAddr, Recorded) {
    route_server(|_, _| ok_with("ok")).await
}

const NOT_FOUND: &[u8] = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";

/// Serves `body` at `/proxy.pac` (404 elsewhere); counts the fetches.
async fn pac_server(body: &str) -> (Url, Recorded) {
    let body = body.to_owned();
    let (addr, fetched) = route_server(move |_, path| {
        if path == "/proxy.pac" {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        } else {
            NOT_FOUND.to_vec()
        }
    })
    .await;
    (
        Url::parse(&format!("http://{addr}/proxy.pac")).unwrap(),
        fetched,
    )
}

/// `body` in a temp `.pac` file; keep the dir alive for the test.
fn pac_file(body: &str) -> (tempfile::TempDir, Url) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("proxy.pac");
    std::fs::write(&path, body).unwrap();
    let url = Url::from_file_path(&path).unwrap();
    (dir, url)
}

fn find_proxy(result: &str) -> String {
    format!("function FindProxyForURL(u, h) {{ return \"{result}\"; }}")
}

/// What an authenticating proxy observed: connections, first lines and the
/// `Proxy-Authorization` value of each request (`None` = header absent).
#[derive(Clone, Default)]
struct AuthLog {
    connections: Arc<AtomicUsize>,
    first_lines: Arc<Mutex<Vec<String>>>,
    credentials: Arc<Mutex<Vec<Option<String>>>>,
}

/// HTTP proxy requiring `Proxy-Authorization: <expected>`: otherwise `407` and close;
/// when it matches, tunnels CONNECT or forwards absolute-form like `http_proxy()`.
async fn http_proxy_with_auth(expected: &str) -> (SocketAddr, AuthLog) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let log = AuthLog::default();
    let seen = log.clone();
    let expected = expected.to_owned();
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            seen.connections.fetch_add(1, Ordering::SeqCst);
            let seen = seen.clone();
            let expected = expected.clone();
            tokio::spawn(async move {
                let raw = read_request(&mut client).await;
                let (request_line, _) = split_head(&raw);
                let head = String::from_utf8_lossy(&raw).into_owned();
                let credentials = header_lines(&head)
                    .into_iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("proxy-authorization"))
                    .map(|(_, value)| value.trim().to_owned());
                seen.first_lines.lock().unwrap().push(request_line.clone());
                seen.credentials.lock().unwrap().push(credentials.clone());
                if credentials.as_deref() != Some(expected.as_str()) {
                    let _ = client
                        .write_all(
                            b"HTTP/1.1 407 Proxy Authentication Required\r\n\
                              Proxy-Authenticate: Basic realm=\"test\"\r\n\
                              Content-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let _ = client.shutdown().await;
                    return;
                }
                let mut parts = request_line.split(' ');
                let method = parts.next().unwrap_or_default();
                let target = parts.next().unwrap_or_default();
                if method == "CONNECT" {
                    let mut upstream = TcpStream::connect(target).await.unwrap();
                    client
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await
                        .unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                } else {
                    let url = Url::parse(target).unwrap();
                    let origin = format!(
                        "{}:{}",
                        url.host_str().unwrap(),
                        url.port_or_known_default().unwrap()
                    );
                    let mut upstream = TcpStream::connect(origin).await.unwrap();
                    upstream.write_all(&raw).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                }
            });
        }
    });
    (addr, log)
}

/// `Basic base64("u:p")`.
const BASIC_U_P: &str = "Basic dTpw";

fn assert_no_secret(e: &HttpError, secret: &str) {
    let message = e.to_string();
    assert!(!message.contains(secret), "message leaks secret: {message}");
    for (key, value) in e.args() {
        assert!(!value.contains(secret), "arg {key} leaks secret: {value}");
    }
    let debug = format!("{e:?}");
    assert!(!debug.contains(secret), "Debug leaks secret: {debug}");
}

// ---------------------------------------------------------------- modes

#[tokio::test(flavor = "multi_thread")]
async fn ac17_off_mode_routes_direct_even_with_proxy_url() {
    let cfg = ProxyConfig {
        mode: ProxyMode::Off,
        ..manual("http://127.0.0.1:3128", "")
    };
    assert_eq!(routes_for(cfg, "http://api.test/").await, ["DIRECT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_manual_routes_through_proxy_except_no_proxy() {
    let cfg = manual("http://127.0.0.1:3128", "localhost");
    assert_eq!(
        routes_for(cfg.clone(), "http://127.0.0.1:8080/x").await,
        ["http 127.0.0.1:3128"]
    );
    assert_eq!(
        routes_for(cfg.clone(), "https://api.test/").await,
        ["http 127.0.0.1:3128"]
    );
    assert_eq!(routes_for(cfg, "http://localhost:8080/x").await, ["DIRECT"]);
    assert_eq!(
        routes_for(manual("socks5://127.0.0.1:1080", ""), "http://api.test/").await,
        ["socks5 127.0.0.1:1080"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_manual_send_uses_proxy_and_no_proxy_goes_direct() {
    let (proxy, log) = http_proxy().await;
    let (addr, requests) = target().await;
    let options = with_resolver(resolver(manual(&format!("http://{proxy}"), "localhost")));

    let req = resolved("GET", &format!("http://127.0.0.1:{}/via", addr.port()));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(log.connections(), 1, "proxy connections for 127.0.0.1");
    assert_eq!(
        log.first_lines(),
        [format!("GET http://127.0.0.1:{}/via HTTP/1.1", addr.port())]
    );

    let req = resolved("GET", &format!("http://localhost:{}/direct", addr.port()));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(log.connections(), 1, "localhost must bypass the proxy");
    assert_eq!(requests.lock().unwrap().len(), 2, "target requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_manual_socks5_send() {
    let (proxy, log) = socks5_proxy().await;
    let (addr, _) = target().await;
    let options = with_resolver(resolver(manual(&format!("socks5://{proxy}"), "")));
    let req = resolved("GET", &format!("http://{addr}/"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(log.connections(), 1, "socks5 connections");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_env_mode_reads_proxy_variables_from_config_env() {
    let cfg = env(&[
        ("HTTP_PROXY", "http://127.0.0.1:3128"),
        ("HTTPS_PROXY", "http://127.0.0.1:3129"),
        ("NO_PROXY", ".internal.test"),
    ]);
    assert_eq!(
        routes_for(cfg.clone(), "http://api.example.test/").await,
        ["http 127.0.0.1:3128"]
    );
    assert_eq!(
        routes_for(cfg.clone(), "https://api.example.test/").await,
        ["http 127.0.0.1:3129"]
    );
    assert_eq!(routes_for(cfg, "http://a.internal.test/").await, ["DIRECT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_env_mode_lowercase_and_all_proxy() {
    let cfg = env(&[
        ("http_proxy", "http://127.0.0.1:3128"),
        ("no_proxy", "localhost"),
    ]);
    assert_eq!(
        routes_for(cfg.clone(), "http://api.test/").await,
        ["http 127.0.0.1:3128"]
    );
    assert_eq!(routes_for(cfg, "http://localhost/").await, ["DIRECT"]);

    let cfg = env(&[("ALL_PROXY", "socks5://127.0.0.1:1080")]);
    assert_eq!(
        routes_for(cfg.clone(), "http://api.test/").await,
        ["socks5 127.0.0.1:1080"]
    );
    assert_eq!(
        routes_for(cfg, "https://api.test/").await,
        ["socks5 127.0.0.1:1080"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_env_mode_without_variables_is_direct() {
    assert_eq!(routes_for(env(&[]), "http://api.test/").await, ["DIRECT"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_env_mode_send_goes_through_env_proxy() {
    let (proxy, log) = http_proxy().await;
    let (addr, _) = target().await;
    let options = with_resolver(resolver(env(&[("HTTP_PROXY", &format!("http://{proxy}"))])));
    let req = resolved("GET", &format!("http://{addr}/"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(log.connections(), 1, "proxy connections");
}

// ---------------------------------------------------------------- NO_PROXY matcher

#[test]
fn ac17_b_no_proxy_leading_dot_matches_domain_and_subdomains() {
    assert!(no_proxy_matches(".example.com", "a.example.com", 80));
    assert!(no_proxy_matches(".example.com", "example.com", 443));
    assert!(!no_proxy_matches(".example.com", "badexample.com", 80));
    assert!(!no_proxy_matches(".example.com", "example.org", 80));
}

#[test]
fn ac17_b_no_proxy_cidr_matches_addresses_in_range() {
    assert!(no_proxy_matches("10.0.0.0/8", "10.1.2.3", 80));
    assert!(!no_proxy_matches("10.0.0.0/8", "11.1.2.3", 80));
}

#[test]
fn ac17_b_no_proxy_star_matches_every_host() {
    assert!(no_proxy_matches("*", "anything.test", 80));
    assert!(no_proxy_matches("*", "10.1.2.3", 8443));
}

#[test]
fn ac17_b_no_proxy_host_with_port_matches_only_that_port() {
    assert!(no_proxy_matches("host:8080", "host", 8080));
    assert!(!no_proxy_matches("host:8080", "host", 80));
}

#[test]
fn ac17_b_no_proxy_list_is_comma_separated() {
    let list = "localhost, .corp.test,10.0.0.0/8";
    assert!(no_proxy_matches(list, "localhost", 80));
    assert!(no_proxy_matches(list, "git.corp.test", 443));
    assert!(no_proxy_matches(list, "10.9.9.9", 80));
    assert!(!no_proxy_matches(list, "api.test", 80));
    assert!(!no_proxy_matches("", "localhost", 80));
}

// ---------------------------------------------------------------- PAC

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_result_list_parses_proxy_socks_direct() {
    let (_dir, url) = pac_file(&find_proxy(
        "PROXY 127.0.0.1:3128; SOCKS 127.0.0.1:1080; SOCKS5 127.0.0.1:1081; DIRECT",
    ));
    assert_eq!(
        routes_for(pac(url.as_str()), "http://api.test/").await,
        [
            "http 127.0.0.1:3128",
            "socks5 127.0.0.1:1080",
            "socks5 127.0.0.1:1081",
            "DIRECT"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_sees_the_request_host() {
    let (_dir, url) = pac_file(
        "function FindProxyForURL(u, h) {\n\
           if (h == \"localhost\") { return \"DIRECT\"; }\n\
           return \"PROXY 127.0.0.1:3128\";\n\
         }",
    );
    assert_eq!(
        routes_for(pac(url.as_str()), "http://localhost:8080/").await,
        ["DIRECT"]
    );
    assert_eq!(
        routes_for(pac(url.as_str()), "http://api.test/").await,
        ["http 127.0.0.1:3128"]
    );
}

async fn assert_failover_to_second_proxy(pac_url: &Url, p2: &ProxyLog) {
    let (addr, requests) = target().await;
    let options = with_resolver(resolver(pac(pac_url.as_str())));
    let req = resolved("GET", &format!("http://{addr}/"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(p2.connections(), 1, "P2 connections");
    assert_eq!(
        p2.first_lines(),
        [format!("GET http://{addr}/ HTTP/1.1")],
        "P2 forwarded the request"
    );
    assert_eq!(requests.lock().unwrap().len(), 1, "target requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_file_fails_over_to_second_proxy() {
    let p1 = closed_port().await;
    let (p2, log) = http_proxy().await;
    let (_dir, url) = pac_file(&find_proxy(&format!("PROXY {p1}; PROXY {p2}; DIRECT")));
    assert_failover_to_second_proxy(&url, &log).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_http_url_fails_over_to_second_proxy() {
    let p1 = closed_port().await;
    let (p2, log) = http_proxy().await;
    let (url, _) = pac_server(&find_proxy(&format!("PROXY {p1}; PROXY {p2}; DIRECT"))).await;
    assert_failover_to_second_proxy(&url, &log).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_https_target_fails_over_to_second_proxy_connect() {
    let p1 = closed_port().await;
    let (p2, log) = http_proxy().await;
    let (_dir, url) = pac_file(&find_proxy(&format!("PROXY {p1}; PROXY {p2}")));
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), &ok_with("tunnelled")).await;
    let options = with_resolver(resolver(pac(url.as_str())));
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    assert_eq!(body_text(&completed(&req, &options).await), "tunnelled");
    assert_eq!(log.connections(), 1, "P2 connections");
    let lines = log.first_lines();
    assert!(
        lines.len() == 1 && lines[0].starts_with(&format!("CONNECT {addr} ")),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_failover_reaches_direct_last() {
    let p1 = closed_port().await;
    let (_dir, url) = pac_file(&find_proxy(&format!("PROXY {p1}; DIRECT")));
    let (addr, requests) = target().await;
    let options = with_resolver(resolver(pac(url.as_str())));
    let req = resolved("GET", &format!("http://{addr}/direct"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "target requests");
    let (line, _) = split_head(&requests[0]);
    assert_eq!(line, "GET /direct HTTP/1.1", "direct = origin-form");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_pac_http_body_is_cached_between_requests() {
    let (url, fetched) = pac_server(&find_proxy("DIRECT")).await;
    let resolver = resolver(pac(url.as_str()));
    for target in ["http://a.test/", "http://b.test/"] {
        let routes = resolver.route(&Url::parse(target).unwrap()).await.unwrap();
        assert_eq!(shown(&routes), ["DIRECT"]);
    }
    assert_eq!(fetched.lock().unwrap().len(), 1, "PAC fetches");
}

/// Sends through a PAC resolver that must fail: `http.pac`, the target sees nothing.
async fn assert_pac_error_without_direct(pac_url: &Url) {
    let (addr, requests) = target().await;
    let options = with_resolver(resolver(pac(pac_url.as_str())));
    let req = resolved("GET", &format!("http://{addr}/"));
    let e = tokio::time::timeout(Duration::from_secs(5), failed(&req, &options))
        .await
        .expect("http.pac within 5 s");
    assert_eq!(e.code(), "http.pac");
    assert_eq!(requests.lock().unwrap().len(), 0, "no silent DIRECT");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_pac_syntax_error_is_pac_error_not_direct() {
    let (_dir, url) = pac_file("function FindProxyForURL(u, h) { return \"DIRECT\"; ");
    assert_eq!(
        route_error(pac(url.as_str()), "http://api.test/")
            .await
            .code(),
        "http.pac"
    );
    assert_pac_error_without_direct(&url).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_pac_http_404_is_pac_error_not_direct() {
    let (url, _) = pac_server(&find_proxy("DIRECT")).await;
    let missing = url.join("/missing.pac").unwrap();
    assert_pac_error_without_direct(&missing).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_pac_missing_file_is_pac_error() {
    let dir = tempfile::tempdir().unwrap();
    let url = Url::from_file_path(dir.path().join("absent.pac")).unwrap();
    assert_pac_error_without_direct(&url).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_pac_infinite_loop_is_pac_error_within_5s() {
    let (_dir, url) = pac_file("function FindProxyForURL(u, h) { while (true) {} }");
    assert_pac_error_without_direct(&url).await;
}

// ---------------------------------------------------------------- per hop, settings.proxy

#[tokio::test(flavor = "multi_thread")]
async fn ac17_route_is_resolved_per_redirect_hop() {
    let (proxy, log) = http_proxy().await;
    let (addr, requests) = route_server(|own, path| {
        if path.ends_with("/start") {
            redirect(302, &format!("http://localhost:{}/land", own.port()))
        } else {
            ok_with("landed")
        }
    })
    .await;
    let options = with_resolver(resolver(manual(&format!("http://{proxy}"), "localhost")));
    let req = resolved("GET", &format!("http://127.0.0.1:{}/start", addr.port()));
    assert_eq!(body_text(&completed(&req, &options).await), "landed");
    assert_eq!(
        log.connections(),
        1,
        "only the 127.0.0.1 hop uses the proxy"
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "hops");
    let (second, _) = split_head(&requests[1]);
    assert_eq!(second, "GET /land HTTP/1.1", "localhost hop went direct");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_settings_proxy_direct_bypasses_resolver() {
    let (proxy, log) = http_proxy().await;
    let (addr, requests) = target().await;
    let options = with_resolver(resolver(manual(&format!("http://{proxy}"), "")));
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.proxy = Some("direct".to_owned());
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(log.connections(), 0, "proxy connections");
    assert_eq!(requests.lock().unwrap().len(), 1, "target requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_explicit_settings_proxy_wins_over_resolver() {
    let (resolver_proxy, resolver_log) = http_proxy().await;
    let (tree_proxy, tree_log) = http_proxy().await;
    let (addr, _) = target().await;
    let options = with_resolver(resolver(manual(&format!("http://{resolver_proxy}"), "")));
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.proxy = Some(format!("http://{tree_proxy}"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(tree_log.connections(), 1, "settings.proxy connections");
    assert_eq!(resolver_log.connections(), 0, "resolver proxy connections");
}

// ---------------------------------------------------------------- proxy Basic auth

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_userinfo_sends_basic_on_absolute_form() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let (addr, _) = target().await;
    let mut req = resolved("GET", &format!("http://{addr}/x"));
    req.settings.proxy = Some(format!("http://u:p@{proxy}"));
    assert_eq!(
        body_text(&completed(&req, &SendOptions::default()).await),
        "ok"
    );
    assert_eq!(
        *log.credentials.lock().unwrap(),
        [Some(BASIC_U_P.to_owned())]
    );
    assert_eq!(
        *log.first_lines.lock().unwrap(),
        [format!("GET http://{addr}/x HTTP/1.1")]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_userinfo_sends_basic_on_connect() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), &ok_with("tunnelled")).await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    req.settings.proxy = Some(format!("http://u:p@{proxy}"));
    assert_eq!(
        body_text(&completed(&req, &SendOptions::default()).await),
        "tunnelled"
    );
    assert_eq!(
        *log.credentials.lock().unwrap(),
        [Some(BASIC_U_P.to_owned())]
    );
    let lines = log.first_lines.lock().unwrap().clone();
    assert!(
        lines.len() == 1 && lines[0].starts_with(&format!("CONNECT {addr} ")),
        "{lines:?}"
    );
    assert_eq!(log.connections.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_resolver_proxy_url_userinfo_sends_basic() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let (addr, _) = target().await;
    let options = with_resolver(resolver(manual(&format!("http://u:p@{proxy}"), "")));
    let req = resolved("GET", &format!("http://{addr}/"));
    assert_eq!(body_text(&completed(&req, &options).await), "ok");
    assert_eq!(
        *log.credentials.lock().unwrap(),
        [Some(BASIC_U_P.to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_username_only_url_takes_config_password() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), &ok_with("tunnelled")).await;
    let cfg = ProxyConfig {
        proxy_password: Some("p".to_owned()),
        ..manual(&format!("http://u@{proxy}"), "")
    };
    let options = with_resolver(resolver(cfg));
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    assert_eq!(body_text(&completed(&req, &options).await), "tunnelled");
    assert_eq!(
        *log.credentials.lock().unwrap(),
        [Some(BASIC_U_P.to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_407_on_absolute_form_is_proxy_auth_without_password() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let (addr, requests) = target().await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.proxy = Some(format!("http://u:wr0ngpw@{proxy}"));
    let e = failed(&req, &SendOptions::default()).await;
    assert_eq!(e.code(), "http.proxy_auth");
    assert_no_secret(&e, "wr0ngpw");
    assert_no_secret(&e, "dTp3cjBuZ3B3"); // base64("u:wr0ngpw")
    assert_eq!(log.connections.load(Ordering::SeqCst), 1);
    assert_eq!(requests.lock().unwrap().len(), 0, "target requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_407_on_connect_is_proxy_auth_without_password() {
    let (proxy, _) = http_proxy_with_auth(BASIC_U_P).await;
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), OK_EMPTY).await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    req.settings.proxy = Some(format!("http://u:wr0ngpw@{proxy}"));
    let e = failed(&req, &SendOptions::default()).await;
    assert_eq!(e.code(), "http.proxy_auth");
    assert_no_secret(&e, "wr0ngpw");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_407_without_credentials_is_proxy_auth() {
    let (proxy, log) = http_proxy_with_auth(BASIC_U_P).await;
    let (addr, _) = target().await;
    let options = with_resolver(resolver(manual(&format!("http://{proxy}"), "")));
    let req = resolved("GET", &format!("http://{addr}/"));
    assert_eq!(failed(&req, &options).await.code(), "http.proxy_auth");
    assert_eq!(*log.credentials.lock().unwrap(), [None]);
}

// ---------------------------------------------------------------- Debug masking

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_debug_never_shows_proxy_passwords() {
    for mode in [
        ProxyMode::System,
        ProxyMode::Env,
        ProxyMode::Manual,
        ProxyMode::Pac,
    ] {
        let cfg = ProxyConfig {
            mode,
            proxy_url: Some("http://u:pw1@h:3128".to_owned()),
            proxy_password: Some("pw2".to_owned()),
            ..ProxyConfig::default()
        };
        let resolver = resolver(cfg.clone());
        let options = with_resolver(resolver.clone());
        for (what, debug) in [
            ("ProxyConfig", format!("{cfg:?}")),
            ("resolver", format!("{resolver:?}")),
            ("SendOptions", format!("{options:?}")),
        ] {
            for secret in ["pw1", "pw2"] {
                assert!(
                    !debug.contains(secret),
                    "{mode:?} {what} leaks {secret}: {debug}"
                );
            }
            assert!(debug.contains("***"), "{mode:?} {what} not masked: {debug}");
        }
    }
}
