//! Exact request bytes; response, sizes, timing, SentRequest; timeout, cancel,
//! connect/dns errors. Local servers only.

mod common;

use std::time::{Duration, Instant};

use common::{
    OK_EMPTY, capture_server, captured_headers, pairs, resolved, scripted_server, split_head,
};
use sendrook_http::{Outcome, SendOptions, send};
use sendrook_model::{ResolvedRequest, Response, ResponseBody, SentRequest};
use tokio_util::sync::CancellationToken;

async fn completed(req: &ResolvedRequest) -> (Response, SentRequest) {
    match send(req, &SendOptions::default(), CancellationToken::new()).await {
        Ok(Outcome::Completed { response, sent }) => (response, sent),
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

/// Sends `req` (its URL is rewritten to the capture server) and returns the raw bytes seen.
async fn capture(mut req: ResolvedRequest, path: &str) -> Vec<u8> {
    let (addr, rx) = capture_server(OK_EMPTY).await;
    req.url = format!("http://{addr}{path}");
    completed(&req).await;
    rx.await.expect("captured request")
}

fn lines_named<'a>(lines: &'a [String], name: &str) -> Vec<&'a String> {
    lines
        .iter()
        .filter(|l| {
            l.split_once(':')
                .is_some_and(|(n, _)| n.eq_ignore_ascii_case(name))
        })
        .collect()
}

fn memory_body(response: &Response) -> &[u8] {
    match &response.body {
        ResponseBody::Memory(bytes) => bytes,
        ResponseBody::File(path) => panic!("small body spilled to {}", path.display()),
    }
}

// ---------------------------------------------------------------- request bytes

#[tokio::test(flavor = "multi_thread")]
async fn ac04_request_line_carries_standard_and_custom_methods() {
    for method in [
        "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "PURGE",
    ] {
        let raw = capture(resolved(method, ""), "/m").await;
        let (request_line, _) = split_head(&raw);
        assert_eq!(request_line, format!("{method} /m HTTP/1.1"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_params_are_percent_encoded_into_the_query() {
    let mut req = resolved("GET", "");
    // ResolvedRequest.params holds enabled params only; a disabled one never reaches it.
    req.params = pairs(&[("q", "a b"), ("x", "1")]);
    let raw = capture(req, "/search").await;
    let (request_line, _) = split_head(&raw);
    assert_eq!(request_line, "GET /search?q=a%20b&x=1 HTTP/1.1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_user_headers_keep_order_casing_and_non_adjacent_duplicates() {
    let mut req = resolved("GET", "");
    req.headers = common::headers(&[("x-Trace", "1"), ("Accept", "a"), ("x-Trace", "2")]);
    let raw = capture(req, "/").await;
    let (_, lines) = split_head(&raw);
    let user: Vec<&String> = lines
        .iter()
        .filter(|l| {
            let name = l.split_once(':').map(|(n, _)| n).unwrap_or("");
            name.eq_ignore_ascii_case("x-trace") || name.eq_ignore_ascii_case("accept")
        })
        .collect();
    assert_eq!(user, ["x-Trace: 1", "Accept: a", "x-Trace: 2"]);
    assert!(
        !lines.iter().any(|l| l == "Accept: */*"),
        "auto Accept must yield to the user's"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_user_agent_override_sends_exactly_one_line() {
    let mut req = resolved("GET", "");
    req.headers = common::headers(&[("User-Agent", "x")]);
    let raw = capture(req, "/").await;
    let (_, lines) = split_head(&raw);
    assert_eq!(lines_named(&lines, "user-agent"), ["User-Agent: x"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_disabled_auto_accept_is_not_sent() {
    let mut req = resolved("GET", "");
    req.disabled_auto_headers = vec!["Accept".into()];
    let raw = capture(req, "/").await;
    let (_, lines) = split_head(&raw);
    assert!(lines_named(&lines, "accept").is_empty(), "lines: {lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_default_auto_headers() {
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let req = resolved("GET", &format!("http://{addr}/"));
    completed(&req).await;
    let raw = rx.await.expect("captured request");
    let headers = captured_headers(&raw);
    let values = |name: &str| -> Vec<&str> {
        headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    };
    assert_eq!(values("host"), [addr.to_string().as_str()]);
    let ua = values("user-agent");
    assert_eq!(ua.len(), 1, "headers: {headers:?}");
    assert!(ua[0].starts_with("sendrook/"), "User-Agent = {}", ua[0]);
    assert_eq!(values("accept"), ["*/*"]);
    assert_eq!(values("accept-encoding").len(), 1, "headers: {headers:?}");
}

// ---------------------------------------------------------------- response

#[tokio::test(flavor = "multi_thread")]
async fn ac05_response_status_headers_body_size_and_timing() {
    let addr = scripted_server(
        b"HTTP/1.1 201 Created Here\r\n\
          Set-Cookie: a=1\r\n\
          Content-Type: text/plain\r\n\
          Set-Cookie: b=2\r\n\
          Content-Length: 5\r\n\
          \r\n\
          hello",
        Duration::ZERO,
    )
    .await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/r"))).await;

    assert_eq!(response.status, 201);
    assert_eq!(response.reason, "Created Here");
    let cookies: Vec<&str> = response
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(cookies, ["a=1", "b=2"]);
    assert_eq!(memory_body(&response), b"hello");
    assert!(response.size.wire > 0, "size: {:?}", response.size);
    assert!(response.size.body > 0, "size: {:?}", response.size);

    let t = &response.timing;
    assert!(t.connect > 0, "timing: {t:?}");
    assert!(t.ttfb > 0, "timing: {t:?}");
    assert!(t.total >= t.ttfb, "timing: {t:?}");
    assert_eq!(t.tls, 0, "plain http has no TLS phase: {t:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_hostname_url_measures_dns() {
    let addr = scripted_server(OK_EMPTY, Duration::ZERO).await;
    let url = format!("http://localhost:{}/", addr.port());
    let (response, _) = completed(&resolved("GET", &url)).await;
    assert!(response.timing.dns > 0, "timing: {:?}", response.timing);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_sent_request_matches_wire_bytes() {
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.params = pairs(&[("q", "a b")]);
    req.headers = common::headers(&[("X-One", "1")]);
    let (_, sent) = completed(&req).await;
    let raw = rx.await.expect("captured request");

    assert_eq!(sent.method, "GET");
    assert_eq!(sent.url, format!("http://{addr}/p?q=a%20b"));
    let norm = |h: &[(String, String)]| -> Vec<(String, String)> {
        h.iter()
            .map(|(n, v)| (n.to_ascii_lowercase(), v.clone()))
            .collect()
    };
    let wire = norm(&captured_headers(&raw));
    assert_eq!(norm(&common::sent_pairs(&sent)), wire);
    assert!(wire.iter().any(|(n, _)| n == "host"), "wire: {wire:?}");
    assert!(
        wire.iter().any(|(n, _)| n == "user-agent"),
        "wire: {wire:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_chunked_body_is_read_fully() {
    let addr = scripted_server(
        b"HTTP/1.1 200 OK\r\n\
          Transfer-Encoding: chunked\r\n\
          \r\n\
          5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
        Duration::ZERO,
    )
    .await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(memory_body(&response), b"hello world");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_close_delimited_body_is_read_fully() {
    let addr = scripted_server(
        b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nread until the server closes",
        Duration::ZERO,
    )
    .await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(memory_body(&response), b"read until the server closes");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_content_length_body_is_read_fully() {
    let body = vec![b'z'; 100_000];
    let mut raw = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    raw.extend_from_slice(&body);
    let addr = scripted_server(&raw, Duration::ZERO).await;
    let (response, _) = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(memory_body(&response), body.as_slice());
    assert_eq!(response.size.body, body.len() as u64);
}

// ---------------------------------------------------------------- errors, timeout, cancel

#[tokio::test(flavor = "multi_thread")]
async fn ac06_timeout_errors_quickly() {
    let addr = scripted_server(OK_EMPTY, Duration::from_secs(2)).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.timeout_ms = 200;
    let start = Instant::now();
    let result = send(&req, &SendOptions::default(), CancellationToken::new()).await;
    let elapsed = start.elapsed();
    match result {
        Err(e) => assert_eq!(e.code(), "http.timeout"),
        Ok(_) => panic!("expected http.timeout"),
    }
    assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_timeout_zero_means_no_limit() {
    let addr = scripted_server(OK_EMPTY, Duration::from_millis(300)).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.timeout_ms = 0;
    let (response, _) = completed(&req).await;
    assert_eq!(response.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_cancel_returns_cancelled_not_error() {
    let addr = scripted_server(OK_EMPTY, Duration::from_secs(2)).await;
    let req = resolved("GET", &format!("http://{addr}/"));
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    let start = Instant::now();
    let result = send(&req, &SendOptions::default(), cancel).await;
    let elapsed = start.elapsed();
    assert!(
        matches!(result, Ok(Outcome::Cancelled)),
        "expected Cancelled, got {:?}",
        result
            .map(|o| matches!(o, Outcome::Completed { .. }))
            .map_err(|e| e.code())
    );
    assert!(elapsed < Duration::from_millis(500), "took {elapsed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_closed_port_is_connect_error() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("local addr");
    drop(listener);
    let req = resolved("GET", &format!("http://{addr}/"));
    match send(&req, &SendOptions::default(), CancellationToken::new()).await {
        Err(e) => assert_eq!(e.code(), "http.connect"),
        Ok(_) => panic!("expected http.connect"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_no_name_servers_is_dns_error_without_network() {
    let req = resolved("GET", "http://nonexistent.invalid/");
    let opts = SendOptions {
        dns_servers: Some(vec![]),
        ..SendOptions::default()
    };
    let start = Instant::now();
    let result = send(&req, &opts, CancellationToken::new()).await;
    let elapsed = start.elapsed();
    match result {
        Err(e) => assert_eq!(e.code(), "http.dns"),
        Ok(_) => panic!("expected http.dns"),
    }
    assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
}
