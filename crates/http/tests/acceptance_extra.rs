//! Extra transport checks not asserted by the per-feature suites: final URL and sizes,
//! redirect chains, SOCKS5 proxy errors, user Content-Type. Local servers only, deterministic.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{
    OK_EMPTY, capture_server, headers, ok_with, read_request, redirect, resolved, route_server,
    scripted_server, split_head, tls_acceptor,
};
use sendrook_http::{HttpError, Outcome, SendOptions, send};
use sendrook_model::{RawLang, Redirect, ResolvedBody, ResolvedRequest, Response, SentRequest};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

async fn try_send(req: &ResolvedRequest) -> Result<(Response, SentRequest), HttpError> {
    match send(req, &SendOptions::default(), CancellationToken::new()).await? {
        Outcome::Completed { response, sent } => Ok((response, sent)),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(req: &ResolvedRequest) -> (Response, SentRequest) {
    try_send(req)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

fn header_values(raw: &[u8], name: &str) -> Vec<String> {
    let (_, lines) = split_head(raw);
    lines
        .iter()
        .filter_map(|l| l.split_once(':'))
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_owned())
        .collect()
}

const CREDENTIALS: [(&str, &str); 3] = [
    ("Authorization", "Bearer secret"),
    ("Cookie", "session=1"),
    ("Proxy-Authorization", "Basic abc"),
];

fn assert_no_credentials(raw: &[u8], case: &str) {
    for (name, _) in CREDENTIALS {
        assert!(
            header_values(raw, name).is_empty(),
            "{case}: {name} leaked cross-origin"
        );
    }
}

// ---------------------------------------------------------------- response + SentRequest

/// `SentRequest` carries the *final* URL (after redirects) and the headers really
/// sent on that last hop.
#[tokio::test(flavor = "multi_thread")]
async fn ac05_extra_sent_request_is_the_final_hop() {
    let (addr, recorded) = route_server(|_, path| match path {
        "/start" => redirect(302, "/final?z=1"),
        _ => OK_EMPTY.to_vec(),
    })
    .await;
    let (_, sent) = completed(&resolved("GET", &format!("http://{addr}/start"))).await;
    assert_eq!(sent.url, format!("http://{addr}/final?z=1"));
    let raw = recorded.lock().unwrap()[1].clone();
    let (request_line, _) = split_head(&raw);
    assert_eq!(request_line, "GET /final?z=1 HTTP/1.1");
    let lower = |h: Vec<(String, String)>| -> Vec<(String, String)> {
        h.into_iter()
            .map(|(n, v)| (n.to_ascii_lowercase(), v))
            .collect()
    };
    assert_eq!(
        lower(common::sent_pairs(&sent)),
        lower(common::captured_headers(&raw))
    );
}

/// `size.wire` / `size.body` equal the body length for an identity response.
#[tokio::test(flavor = "multi_thread")]
async fn ac05_extra_sizes_equal_identity_body_length() {
    let addr = scripted_server(&ok_with("hello"), Duration::ZERO).await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.size.wire, 5, "size: {:?}", response.size);
    assert_eq!(response.size.body, 5, "size: {:?}", response.size);
}

// ---------------------------------------------------------------- redirects

/// `redirects` lists URL + status of *every* hop, in order.
#[tokio::test(flavor = "multi_thread")]
async fn ac07_extra_redirects_list_every_hop_in_order() {
    let (addr, _) = route_server(|_, path| match path {
        "/a" => redirect(301, "/b"),
        "/b" => redirect(307, "/c"),
        _ => ok_with("end"),
    })
    .await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/a"))).await;
    assert_eq!(response.status, 200);
    assert_eq!(
        response.redirects,
        [
            Redirect {
                url: format!("http://{addr}/a"),
                status: 301
            },
            Redirect {
                url: format!("http://{addr}/b"),
                status: 307
            },
        ]
    );
}

/// Max N allows exactly N redirects (boundary next to the "3 with max 2" case).
#[tokio::test(flavor = "multi_thread")]
async fn ac07_extra_exactly_max_redirects_succeeds() {
    let (addr, _) = route_server(|_, path| match path {
        "/r1" => redirect(302, "/r2"),
        "/r2" => redirect(302, "/done"),
        _ => ok_with("done"),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/r1"));
    req.settings.max_redirects = 2;
    let (response, _) = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.redirects.len(), 2);
}

/// 302 to a different *host* (same port) drops credentials and recomputes Host.
#[tokio::test(flavor = "multi_thread")]
async fn ac07_extra_cross_host_redirect_drops_credentials() {
    let (addr, recorded) = route_server(|own, path| match path {
        "/start" => redirect(302, &format!("http://localhost:{}/land", own.port())),
        _ => ok_with("landed"),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/start"));
    req.headers = headers(&CREDENTIALS);
    completed(&req).await;
    let requests = recorded.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        header_values(&requests[0], "authorization"),
        ["Bearer secret"]
    );
    assert_no_credentials(&requests[1], "127.0.0.1 → localhost");
    assert_eq!(
        header_values(&requests[1], "host"),
        [format!("localhost:{}", addr.port())]
    );
}

/// 302 to a different *scheme* (http → https) drops credentials and recomputes Host.
#[tokio::test(flavor = "multi_thread")]
async fn ac07_extra_cross_scheme_redirect_drops_credentials() {
    // HTTPS target that records the decrypted request.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = listener.local_addr().unwrap();
    let acceptor = tls_acceptor(&[b"http/1.1"], None);
    let seen: Arc<Mutex<Option<Vec<u8>>>> = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(tcp).await.unwrap();
        let raw = read_request(&mut tls).await;
        *log.lock().unwrap() = Some(raw);
        let _ = tls.write_all(&ok_with("secure")).await;
        let _ = tls.shutdown().await;
    });
    let location = format!("https://{target}/land");
    let (origin, _) = route_server(move |_, _| redirect(302, &location)).await;

    let mut req = resolved("GET", &format!("http://{origin}/start"));
    req.settings.verify_tls = false;
    req.headers = headers(&CREDENTIALS);
    let (response, _) = completed(&req).await;
    assert_eq!(response.status, 200);
    let raw = seen.lock().unwrap().clone().expect("https target reached");
    assert_no_credentials(&raw, "http → https");
    assert_eq!(header_values(&raw, "host"), [target.to_string()]);
}

// ---------------------------------------------------------------- proxies

/// SOCKS5 proxy not listening → `http.proxy`.
#[tokio::test(flavor = "multi_thread")]
async fn ac09_extra_unreachable_socks5_proxy_is_proxy_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    let target = scripted_server(OK_EMPTY, Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{target}/"));
    req.settings.proxy = Some(format!("socks5://{closed}"));
    match try_send(&req).await {
        Err(e) => assert_eq!(e.code(), "http.proxy"),
        Ok((r, _)) => panic!("expected http.proxy, got status {}", r.status),
    }
}

// ---------------------------------------------------------------- request bodies

/// A user Content-Type is kept for every raw language (not only JSON), and the
/// auto one is not added next to it.
#[tokio::test(flavor = "multi_thread")]
async fn ac13_extra_user_content_type_wins_for_xml_and_text() {
    for (lang, user_type) in [
        (RawLang::Xml, "text/xml; charset=utf-8"),
        (RawLang::Text, "text/csv"),
    ] {
        let (addr, rx) = capture_server(OK_EMPTY).await;
        let mut req = resolved("POST", &format!("http://{addr}/"));
        req.body = ResolvedBody::Raw {
            lang,
            text: "x".into(),
        };
        req.headers = headers(&[("content-type", user_type)]);
        completed(&req).await;
        let raw = rx.await.unwrap();
        assert_eq!(header_values(&raw, "content-type"), [user_type], "{lang:?}");
    }
}
