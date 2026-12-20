//! Transport hardening: empty encoded bodies, wire body of encoded responses, corrupt
//! encodings, cross-origin `Host`, request validation, structured URL/file errors, proxy
//! userinfo, response-head cap and keep-alive peers. Local servers only.

use crate::common;

use std::time::Duration;

use common::{
    OK_EMPTY, headers, http_proxy, keep_alive_server, ok_with, redirect, resolved, route_server,
    scripted_server, split_head, tls_acceptor, tls_server,
};
use sendrook_http::{HttpError, Outcome, SendOptions, send};
use sendrook_model::{
    ClientCert, ResolvedBody, ResolvedPart, ResolvedPartValue, ResolvedRequest, Response,
    ResponseBody,
};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Upper bound for anything that must "complete promptly".
const PROMPT: Duration = Duration::from_secs(5);

async fn try_send(req: &ResolvedRequest) -> Result<Response, HttpError> {
    let opts = SendOptions::default();
    let sent = send(req, &opts, CancellationToken::new());
    match tokio::time::timeout(PROMPT, sent)
        .await
        .expect("send did not complete promptly")?
    {
        Outcome::Completed { response, .. } => Ok(response),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(req: &ResolvedRequest) -> Response {
    try_send(req)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

async fn failed(req: &ResolvedRequest) -> HttpError {
    match try_send(req).await {
        Err(e) => e,
        Ok(r) => panic!("expected an error, got status {}", r.status),
    }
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

// ------------------------------------------------ empty bodies with Content-Encoding

#[tokio::test(flavor = "multi_thread")]
async fn head_with_gzip_encoding_has_empty_body_and_no_encoding() {
    let addr = scripted_server(
        b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 31\r\n\r\n",
        Duration::ZERO,
    )
    .await;
    let response = completed(&resolved("HEAD", &format!("http://{addr}/"))).await;
    assert_eq!(response.body, ResponseBody::Memory(Vec::new()));
    assert_eq!(response.encoding, None);
    assert_eq!(response.size.body, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_content_with_br_encoding_has_empty_body_and_no_encoding() {
    let addr = scripted_server(
        b"HTTP/1.1 204 No Content\r\nContent-Encoding: br\r\n\r\n",
        Duration::ZERO,
    )
    .await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.status, 204);
    assert_eq!(response.body, ResponseBody::Memory(Vec::new()));
    assert_eq!(response.encoding, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn zero_length_gzip_body_is_not_decoded() {
    let addr = scripted_server(
        b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 0\r\n\r\n",
        Duration::ZERO,
    )
    .await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.body, ResponseBody::Memory(Vec::new()));
    assert_eq!(response.encoding, None);
}

// ------------------------------------------------ wire body of encoded responses

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut enc, data).unwrap();
    enc.finish().unwrap()
}

fn gzip_response(body: &[u8]) -> Vec<u8> {
    let mut raw = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    raw
}

#[tokio::test(flavor = "multi_thread")]
async fn gzip_response_keeps_the_compressed_wire_body() {
    let compressed = gzip(&b"sendrook ".repeat(200));
    let addr = scripted_server(&gzip_response(&compressed), Duration::ZERO).await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.encoding.as_deref(), Some("gzip"));
    assert_eq!(response.wire_body, Some(ResponseBody::Memory(compressed)));
}

#[tokio::test(flavor = "multi_thread")]
async fn wire_body_over_the_spill_limit_goes_to_a_file() {
    let compressed = gzip(&b"sendrook ".repeat(200));
    let addr = scripted_server(&gzip_response(&compressed), Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = 16;
    let response = completed(&req).await;
    let Some(ResponseBody::File(path)) = &response.wire_body else {
        panic!("wire body not spilled: {:?}", response.wire_body);
    };
    assert_eq!(std::fs::read(path).unwrap(), compressed);
    std::fs::remove_file(path).unwrap();
    if let ResponseBody::File(path) = &response.body {
        std::fs::remove_file(path).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn plain_response_has_no_wire_body() {
    let addr = scripted_server(&ok_with("plain"), Duration::ZERO).await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.wire_body, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn corrupt_gzip_body_is_a_body_error() {
    let addr = scripted_server(
        &gzip_response(b"this is not gzip data at all"),
        Duration::ZERO,
    )
    .await;
    let err = failed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(err.code(), "http.body");
}

// ------------------------------------------------ cross-origin Host

#[tokio::test(flavor = "multi_thread")]
async fn cross_origin_redirect_drops_user_host_header() {
    let (target, target_log) = route_server(|_, _| ok_with("landed")).await;
    let location = format!("http://{target}/land");
    let (origin, _) = route_server(move |_, _| redirect(302, &location)).await;

    let mut req = resolved("GET", &format!("http://{origin}/start"));
    req.headers = headers(&[("Host", "spoofed.example")]);
    completed(&req).await;

    let raw = target_log.lock().unwrap()[0].clone();
    assert_eq!(header_values(&raw, "host"), [target.to_string()]);
}

// ------------------------------------------------ request validation

/// Sends `req` (URL pointed at a fresh listener) and asserts `http.invalid_request`
/// without any connection reaching the listener.
async fn assert_rejected_before_connect(mut req: ResolvedRequest, case: &str) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    req.url = format!("http://{addr}/");
    assert_eq!(failed(&req).await.code(), "http.invalid_request", "{case}");
    let accepted = tokio::time::timeout(Duration::from_millis(200), listener.accept()).await;
    assert!(accepted.is_err(), "{case}: a connection was made");
}

#[tokio::test(flavor = "multi_thread")]
async fn crlf_in_header_value_is_rejected_before_connecting() {
    let mut req = resolved("GET", "");
    req.headers = headers(&[("X-Test", "a\r\nX-Injected: 1")]);
    assert_rejected_before_connect(req, "CRLF").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_header_values_names_and_methods_are_rejected() {
    for (case, method, name, value) in [
        ("LF value", "GET", "X-Test", "a\nb"),
        ("CR value", "GET", "X-Test", "a\rb"),
        ("NUL value", "GET", "X-Test", "a\0b"),
        ("space in name", "GET", "Bad Name", "v"),
        ("colon in name", "GET", "Bad:Name", "v"),
        ("empty name", "GET", "", "v"),
        ("space in method", "GE T", "X-Test", "v"),
        ("empty method", "", "X-Test", "v"),
    ] {
        let mut req = resolved(method, "");
        req.headers = headers(&[(name, value)]);
        assert_rejected_before_connect(req, case).await;
    }
}

// ------------------------------------------------ structured URL / file errors

#[tokio::test(flavor = "multi_thread")]
async fn bad_urls_are_invalid_url_errors() {
    for url in ["not a url", "ftp://example.com/file", "http://"] {
        let e = failed(&resolved("GET", url)).await;
        assert_eq!(e.code(), "http.invalid_url", "{url}");
        assert!(
            matches!(&e, HttpError::InvalidUrl { url: u, .. } if u.as_str() == url),
            "{url}: {e:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn redirect_to_unsupported_scheme_is_invalid_url() {
    let (addr, _) = route_server(|_, _| redirect(302, "ftp://elsewhere/file")).await;
    let e = failed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(e.code(), "http.invalid_url");
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_body_files_are_read_file_errors() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.bin");
    let target = scripted_server(OK_EMPTY, Duration::ZERO).await;

    let mut binary = resolved("POST", &format!("http://{target}/"));
    binary.body = ResolvedBody::Binary(missing.clone());
    let mut multipart = binary.clone();
    multipart.body = ResolvedBody::Multipart(vec![ResolvedPart {
        name: "file".into(),
        value: ResolvedPartValue::File {
            path: missing.clone(),
            file_name: "missing.bin".into(),
            content_type: None,
        },
    }]);

    for (case, req) in [("binary", binary), ("multipart", multipart)] {
        match failed(&req).await {
            HttpError::ReadFile { path, .. } => assert_eq!(path, missing, "{case}"),
            other => panic!("{case}: expected http.read_file, got {}", other.code()),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_client_cert_file_is_read_file_error() {
    let dir = tempfile::tempdir().unwrap();
    let cert = dir.path().join("absent.crt");
    let key = dir.path().join("absent.key");
    let addr = tls_server(tls_acceptor(&[b"http/1.1"], None), OK_EMPTY).await;
    let mut req = resolved("GET", &format!("https://{addr}/"));
    req.settings.verify_tls = false;
    req.settings.client_cert = Some(ClientCert::new(
        cert.to_string_lossy(),
        key.to_string_lossy(),
    ));
    assert_eq!(failed(&req).await.code(), "http.read_file");
}

// ------------------------------------------------ proxy userinfo

#[tokio::test(flavor = "multi_thread")]
async fn absolute_form_target_omits_userinfo() {
    let target = scripted_server(&ok_with("ok"), Duration::ZERO).await;
    let (proxy, log) = http_proxy().await;
    let mut req = resolved("GET", &format!("http://user:pw@{target}/x"));
    req.settings.proxy = Some(format!("http://{proxy}"));
    completed(&req).await;
    assert_eq!(
        log.first_lines(),
        [format!("GET http://{target}/x HTTP/1.1")]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn proxy_errors_do_not_leak_proxy_credentials() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed = listener.local_addr().unwrap();
    drop(listener);
    for proxy in [
        format!("http://alice:s3cret@{closed}"),
        format!("socks5://alice:s3cret@{closed}"),
    ] {
        let mut req = resolved("GET", "http://127.0.0.1:9/");
        req.settings.proxy = Some(proxy.clone());
        let e = failed(&req).await;
        assert_eq!(e.code(), "http.proxy", "{proxy}");
        let message = e.to_string();
        assert!(
            !message.contains("s3cret") && !message.contains("alice"),
            "{proxy}: {message}"
        );
    }
}

// ------------------------------------------------ response head cap

#[tokio::test(flavor = "multi_thread")]
async fn oversized_response_head_is_protocol_error() {
    let mut head = b"HTTP/1.1 200 OK\r\nX-Big: ".to_vec();
    head.extend(std::iter::repeat_n(b'a', 300 * 1024));
    // No end of head, connection held open: only the cap can stop the read.
    let addr = keep_alive_server(&head).await;
    let e = failed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(e.code(), "http.protocol");
}

// ------------------------------------------------ keep-alive peers

#[tokio::test(flavor = "multi_thread")]
async fn keep_alive_content_length_body_completes() {
    let addr = keep_alive_server(&ok_with("hello")).await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.body, ResponseBody::Memory(b"hello".to_vec()));
}

#[tokio::test(flavor = "multi_thread")]
async fn keep_alive_chunked_body_completes() {
    let addr = keep_alive_server(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
    )
    .await;
    let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
    assert_eq!(response.body, ResponseBody::Memory(b"hello".to_vec()));
}

#[tokio::test(flavor = "multi_thread")]
async fn keep_alive_head_with_content_length_completes() {
    let addr = keep_alive_server(b"HTTP/1.1 200 OK\r\nContent-Length: 1234\r\n\r\n").await;
    let response = completed(&resolved("HEAD", &format!("http://{addr}/"))).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.body, ResponseBody::Memory(Vec::new()));
}
