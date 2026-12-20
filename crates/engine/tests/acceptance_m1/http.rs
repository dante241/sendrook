//! Transport: automatic headers (display = wire), TLS info, wire body, extra roots.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_engine::CancellationToken;
use sendrook_http::{HttpError, Outcome, SendOptions, auto_headers};
use sendrook_model::{
    RawLang, RequestSettings, ResolvedBody, ResolvedRequest, Response, ResponseBody, SentRequest,
};

use crate::m1::common::{
    OK, h2_server, header, serve, serve_static, tls, tls_server, wire_headers,
};

fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

fn insecure(mut r: ResolvedRequest) -> ResolvedRequest {
    r.settings.verify_tls = false;
    r
}

async fn send_with(
    req: &ResolvedRequest,
    opts: &SendOptions,
) -> Result<(Response, SentRequest), HttpError> {
    match sendrook_http::send(req, opts, CancellationToken::new()).await? {
        Outcome::Completed { response, sent } => Ok((response, sent)),
        Outcome::Cancelled => panic!("unexpected cancel"),
    }
}

async fn send_ok(req: &ResolvedRequest) -> (Response, SentRequest) {
    match send_with(req, &SendOptions::default()).await {
        Ok(v) => v,
        Err(e) => panic!("send failed: {} {e}", e.code()),
    }
}

fn body_len(body: &ResponseBody) -> u64 {
    match body {
        ResponseBody::Memory(b) => b.len() as u64,
        ResponseBody::File(p) => std::fs::metadata(p).unwrap().len(),
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

#[test]
fn ac06_d_auto_headers_listed() {
    let rows = auto_headers(&resolved("GET", "http://127.0.0.1:9/x"));
    let get = |name: &str| {
        rows.iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| panic!("auto header {name}"))
    };
    assert!(
        get("User-Agent")
            .value
            .as_deref()
            .unwrap()
            .starts_with("sendrook/")
    );
    assert_eq!(get("Accept").value.as_deref(), Some("*/*"));
    assert!(get("Host").value.is_some());
    assert!(rows.iter().all(|r| !r.disabled && !r.overridden));
}

#[test]
fn ac06_e_disabled_auto_header_flagged() {
    let mut req = resolved("GET", "http://127.0.0.1:9/x");
    req.disabled_auto_headers = vec!["Accept".into()];
    let rows = auto_headers(&req);
    let accept = rows
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case("Accept"))
        .unwrap();
    assert!(accept.disabled);
}

#[tokio::test]
async fn ac06_f_user_header_overrides_auto() {
    let server = serve_static(OK);
    let mut req = resolved("GET", &format!("{}/x", server.base));
    req.headers = vec![header("user-agent", "x")];
    let ua = auto_headers(&req)
        .into_iter()
        .find(|r| r.name.eq_ignore_ascii_case("User-Agent"))
        .unwrap();
    assert!(ua.overridden);
    assert!(ua.value.as_deref().unwrap().starts_with("sendrook/"));
    send_ok(&req).await;
    let ua_lines: Vec<(String, String)> = wire_headers(&server.last())
        .into_iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .collect();
    assert_eq!(ua_lines, vec![("user-agent".to_string(), "x".to_string())]);
}

#[tokio::test]
async fn ac06_g_auto_headers_equal_wire_headers() {
    let server = serve_static(OK);
    let mut req = resolved("POST", &format!("{}/x", server.base));
    req.headers = vec![header("X-User", "1")];
    req.body = ResolvedBody::Raw {
        lang: RawLang::Text,
        text: "hello".into(),
    };
    let rows = auto_headers(&req);
    send_ok(&req).await;
    let wire = wire_headers(&server.last());
    let auto_on_wire: Vec<(String, String)> = wire
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("X-User"))
        .cloned()
        .collect();
    let active: Vec<_> = rows
        .iter()
        .filter(|r| !r.disabled && !r.overridden)
        .collect();
    assert_eq!(active.len(), auto_on_wire.len(), "{rows:?} vs {wire:?}");
    for row in active {
        let (_, value) = auto_on_wire
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&row.name))
            .unwrap_or_else(|| panic!("{} not on the wire: {wire:?}", row.name));
        if let Some(expected) = &row.value {
            assert_eq!(value, expected, "{}", row.name);
        } else {
            assert!(row.name.eq_ignore_ascii_case("Content-Length"));
            assert_eq!(value, "5");
        }
    }
}

#[tokio::test]
async fn ac22_a_tls13_h2_info() {
    let t = tls(&[b"h2"]);
    let addr = h2_server(t.acceptor).await;
    let (resp, _) = send_ok(&insecure(resolved(
        "GET",
        &format!("https://localhost:{}/", addr.port()),
    )))
    .await;
    let info = resp.tls.expect("tls info");
    assert_eq!(info.version, "TLSv1.3");
    assert!(info.cipher.starts_with("TLS13_"), "{}", info.cipher);
    assert_eq!(info.alpn.as_deref(), Some("h2"));
}

#[tokio::test]
async fn ac22_b_peer_certificate_subject_and_expiry() {
    let t = tls(&[b"http/1.1"]);
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let (resp, _) = send_ok(&insecure(resolved(
        "GET",
        &format!("https://localhost:{}/", addr.port()),
    )))
    .await;
    let info = resp.tls.expect("tls info");
    let leaf = &info.peer_certs[0];
    assert!(leaf.subject.contains("CN=localhost"), "{}", leaf.subject);
    assert!(leaf.issuer.contains("Sendrook Test CA"), "{}", leaf.issuer);
    assert!(leaf.not_after > now());
}

#[tokio::test]
async fn ac22_c_plain_http_has_no_tls_and_insecure_still_collects() {
    let server = serve_static(OK);
    let (resp, _) = send_ok(&resolved("GET", &format!("{}/", server.base))).await;
    assert!(resp.tls.is_none());

    let t = tls(&[b"http/1.1"]);
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let req = insecure(resolved(
        "GET",
        &format!("https://127.0.0.1:{}/", addr.port()),
    ));
    assert!(!req.settings.verify_tls);
    let (resp, _) = send_ok(&req).await;
    assert!(resp.tls.is_some());
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}

#[tokio::test]
async fn ac22_d_gzip_keeps_wire_body() {
    let plain = "hello hello hello hello hello hello".repeat(50);
    let packed = gzip(plain.as_bytes());
    let packed_len = packed.len();
    let server = serve(move |_| {
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            packed.len()
        )
        .into_bytes();
        reply.extend_from_slice(&packed);
        reply
    });
    let (resp, _) = send_ok(&resolved("GET", &format!("{}/", server.base))).await;
    assert_eq!(resp.encoding.as_deref(), Some("gzip"));
    assert_eq!(body_len(&resp.body), plain.len() as u64);
    let wire = resp.wire_body.expect("wire body");
    assert_eq!(body_len(&wire), packed_len as u64);
}

#[tokio::test]
async fn ac22_e_corrupt_gzip_is_body_error() {
    let server = serve(|_| {
        let junk = b"this is not gzip at all";
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            junk.len()
        )
        .into_bytes();
        reply.extend_from_slice(junk);
        reply
    });
    let err = send_with(
        &resolved("GET", &format!("{}/", server.base)),
        &SendOptions::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.code(), "http.body");
}

#[tokio::test]
async fn ac20_d_extra_roots_trust_self_signed_ca() {
    let t = tls(&[b"http/1.1"]);
    let dir = tempfile::tempdir().unwrap();
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, &t.ca_pem).unwrap();
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let req = resolved("GET", &format!("https://localhost:{}/", addr.port()));
    assert!(req.settings.verify_tls);

    let without = send_with(&req, &SendOptions::default()).await;
    assert_eq!(without.unwrap_err().code(), "http.tls");

    let opts = SendOptions {
        dns_servers: None,
        extra_roots: vec![ca],
        ..Default::default()
    };
    let (resp, _) = send_with(&req, &opts).await.unwrap();
    assert_eq!(resp.status, 200);
}

#[tokio::test]
async fn ac20_i_non_pem_ca_is_tls_error() {
    let t = tls(&[b"http/1.1"]);
    let dir = tempfile::tempdir().unwrap();
    let ca = dir.path().join("ca.pem");
    std::fs::write(&ca, "not a certificate").unwrap();
    let addr = tls_server(t.acceptor, |_| OK.to_vec()).await;
    let opts = SendOptions {
        dns_servers: None,
        extra_roots: vec![ca],
        ..Default::default()
    };
    let req = resolved("GET", &format!("https://localhost:{}/", addr.port()));
    assert_eq!(send_with(&req, &opts).await.unwrap_err().code(), "http.tls");

    let missing = SendOptions {
        dns_servers: None,
        extra_roots: vec![dir.path().join("missing.pem")],
        ..Default::default()
    };
    assert_eq!(
        send_with(&req, &missing).await.unwrap_err().code(),
        "http.read_file"
    );
}
