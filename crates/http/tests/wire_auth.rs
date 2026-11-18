//! Per-hop wire auth (M3B T7): Digest 401 retry (AC-08), AWS SigV4 signed per hop
//! (AC-13.a/b), cross-origin drop of auth. The local servers verify every credential
//! themselves from the bytes they received, with the pure `sendrook_auth` functions.
//! Local servers only (AR-101).

use std::collections::HashMap;
use std::io::Write as _;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_auth::digest::{self, Challenge, DigestCredentials};
use sendrook_auth::sigv4::{self, SigV4Input};
use sendrook_http::{HopClock, HopEntropy, HttpError, Outcome, SendOptions, send};
use sendrook_model::{
    AuthPlacement, DigestAlgorithm, HeaderOrigin, HeaderOriginKind, RawLang, Redirect,
    RequestSettings, ResolvedBody, ResolvedHeader, ResolvedPart, ResolvedPartValue,
    ResolvedRequest, Response, SentRequest, WireAuth,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

// ---------------------------------------------------------------- local server

/// One request as the server received it.
#[derive(Debug, Clone)]
struct Req {
    method: String,
    /// Path + query exactly as on the request line.
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Req {
    fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.all(name).first().copied()
    }

    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }
}

type Log = Arc<Mutex<Vec<Req>>>;

/// Serves any number of connections, one request each: `handler(index, request)` gives
/// the raw response, `index` being the number of requests received before this one.
async fn serve<F>(handler: F) -> (SocketAddr, Log)
where
    F: Fn(usize, &Req) -> Vec<u8> + Send + Sync + 'static,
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
            let index = {
                let mut seen = seen.lock().unwrap();
                seen.push(req.clone());
                seen.len() - 1
            };
            let _ = stream.write_all(&handler(index, &req)).await;
            let _ = stream.shutdown().await;
        }
    });
    (addr, log)
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end - 4]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let method = request_line.next()?.to_owned();
    let target = request_line.next()?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_owned(), v.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    while buf.len() < head_end + length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some(Req {
        method,
        target,
        headers,
        body: buf[head_end..].to_vec(),
    })
}

fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} X\r\n");
    for (n, v) in headers {
        out.push_str(&format!("{n}: {v}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    out.into_bytes()
}

fn challenge(params: &str) -> Vec<u8> {
    reply(
        401,
        &[("WWW-Authenticate", &format!("Digest {params}"))],
        "",
    )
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

fn origin(kind: HeaderOriginKind) -> HeaderOrigin {
    HeaderOrigin {
        kind,
        id: None,
        name: None,
    }
}

fn header(name: &str, value: &str, kind: HeaderOriginKind) -> ResolvedHeader {
    ResolvedHeader {
        name: name.into(),
        value: value.into(),
        origin: origin(kind),
    }
}

const CNONCE: &str = "0a4f113b";
const PASSWORD: &str = "pw";

fn digest_auth() -> WireAuth {
    WireAuth::Digest {
        username: "u".into(),
        password: PASSWORD.into(),
        algorithm: None,
        qop: None,
    }
}

fn opts() -> SendOptions {
    SendOptions {
        auth_cnonce: Some(HopEntropy(Arc::new(|| CNONCE.to_owned()))),
        auth_clock: Some(HopClock(Arc::new(signing_time))),
        ..SendOptions::default()
    }
}

async fn try_send(req: &ResolvedRequest) -> Result<(Response, SentRequest), HttpError> {
    match send(req, &opts(), CancellationToken::new()).await? {
        Outcome::Completed { response, sent } => Ok((response, sent)),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(req: &ResolvedRequest) -> (Response, SentRequest) {
    try_send(req)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

fn sent_values(sent: &SentRequest, name: &str) -> Vec<String> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .collect()
}

fn count(log: &Log) -> usize {
    log.lock().unwrap().len()
}

fn requests(log: &Log) -> Vec<Req> {
    log.lock().unwrap().clone()
}

// ---------------------------------------------------------------- Digest verification

/// `name=value` / `name="value"` params of an auth header value (scheme already removed).
fn auth_params(s: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut chars = s.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        let name: String = std::iter::from_fn(|| chars.next_if(|c| *c != '=')).collect();
        if name.is_empty() || chars.next().is_none() {
            return out;
        }
        let mut value = String::new();
        if chars.next_if_eq(&'"').is_some() {
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => value.extend(chars.next()),
                    c => value.push(c),
                }
            }
        } else {
            value = std::iter::from_fn(|| chars.next_if(|c| *c != ',')).collect();
        }
        out.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
}

/// Whether `req` carries a Digest `Authorization` answering `realm`/`nonce`/`alg` for its
/// own request target, recomputed from the received bytes, nc and cnonce.
fn digest_ok(req: &Req, realm: &str, nonce: &str, alg: DigestAlgorithm) -> bool {
    let Some(value) = req.header("authorization") else {
        return false;
    };
    let Some(rest) = value.strip_prefix("Digest ") else {
        return false;
    };
    let p = auth_params(rest);
    let get = |k: &str| p.get(k).cloned().unwrap_or_default();
    if get("uri") != req.target || get("realm") != realm || get("nonce") != nonce {
        return false;
    }
    let Ok(nc) = u32::from_str_radix(&get("nc"), 16) else {
        return false;
    };
    let ch = Challenge {
        realm: realm.into(),
        nonce: nonce.into(),
        opaque: None,
        algorithm: alg,
        qop: vec![get("qop")],
        stale: false,
    };
    let cred = DigestCredentials {
        username: get("username"),
        password: PASSWORD.into(),
    };
    let Ok(expected) = digest::respond(
        &ch,
        &cred,
        &req.method,
        &req.target,
        &req.body,
        &get("cnonce"),
        nc,
    ) else {
        return false;
    };
    let expected = auth_params(expected.strip_prefix("Digest ").unwrap_or_default());
    get("username") == "u" && expected.get("response") == p.get("response")
}

// ---------------------------------------------------------------- AC-08 Digest

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_digest_401_retried_once_with_rfc7616_response() {
    let (addr, log) = serve(|_, req| {
        if digest_ok(req, "r", "n1", DigestAlgorithm::Md5) {
            reply(200, &[], "ok")
        } else {
            challenge(r#"realm="r", nonce="n1", qop="auth", algorithm=MD5"#)
        }
    })
    .await;
    let url = format!("http://{addr}/p");
    let mut req = resolved("GET", &url);
    req.auth = digest_auth();

    let (response, sent) = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(count(&log), 2, "exactly one retry");
    let seen = requests(&log);
    assert!(seen[0].header("authorization").is_none());

    let ch = Challenge {
        realm: "r".into(),
        nonce: "n1".into(),
        opaque: None,
        algorithm: DigestAlgorithm::Md5,
        qop: vec!["auth".into()],
        stale: false,
    };
    let cred = DigestCredentials {
        username: "u".into(),
        password: PASSWORD.into(),
    };
    let expected = digest::respond(&ch, &cred, "GET", "/p", b"", CNONCE, 1).unwrap();
    assert_eq!(seen[1].all("authorization"), [expected.as_str()]);
    assert!(expected.contains(r#"username="u", realm="r", nonce="n1", uri="/p", algorithm=MD5"#));
    assert!(expected.contains(&format!(r#"qop=auth, nc=00000001, cnonce="{CNONCE}""#)));

    // SentRequest is the retried request; the 401 hop is listed in redirects.
    assert_eq!(sent_values(&sent, "authorization"), [expected]);
    assert_eq!(
        response.redirects,
        [Redirect {
            url: url.clone(),
            status: 401
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_digest_sha256_auth_int_hashes_encoded_body() {
    let (addr, log) = serve(|_, req| {
        if digest_ok(req, "r", "n1", DigestAlgorithm::Sha256) {
            reply(200, &[], "ok")
        } else {
            challenge(r#"realm="r", nonce="n1", qop="auth-int", algorithm=SHA-256"#)
        }
    })
    .await;
    let mut req = resolved("POST", &format!("http://{addr}/p"));
    req.body = ResolvedBody::Raw {
        lang: RawLang::Json,
        text: r#"{"a":1}"#.into(),
    };
    req.auth = digest_auth();

    let (response, sent) = completed(&req).await;
    assert_eq!(response.status, 200);
    let seen = requests(&log);
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].body, br#"{"a":1}"#);
    let auth = sent_values(&sent, "authorization").join("");
    assert!(auth.contains("algorithm=SHA-256"), "{auth}");
    assert!(auth.contains("qop=auth-int"), "{auth}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_second_401_is_the_result() {
    let (addr, log) = serve(|_, _| challenge(r#"realm="r", nonce="n1", qop="auth""#)).await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.auth = digest_auth();

    let (response, sent) = completed(&req).await;
    assert_eq!(response.status, 401);
    assert_eq!(count(&log), 2, "no retry loop");
    assert_eq!(sent_values(&sent, "authorization").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_challenge_without_nonce_is_invalid() {
    let (addr, _) = serve(|_, _| challenge(r#"realm="r", qop="auth""#)).await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.auth = digest_auth();

    match try_send(&req).await {
        Err(e) => assert_eq!(e.code(), "auth.digest_challenge_invalid"),
        Ok((r, _)) => panic!(
            "expected auth.digest_challenge_invalid, got status {}",
            r.status
        ),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_stale_nonce_gets_one_more_try() {
    let (addr, log) = serve(|i, req| match i {
        0 => challenge(r#"realm="r", nonce="n1", qop="auth""#),
        1 => challenge(r#"realm="r", nonce="n2", qop="auth", stale=true"#),
        _ if digest_ok(req, "r", "n2", DigestAlgorithm::Md5) => reply(200, &[], "ok"),
        _ => challenge(r#"realm="r", nonce="n3", qop="auth""#),
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.auth = digest_auth();

    let (response, _) = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(count(&log), 3);
    let seen = requests(&log);
    assert!(digest_ok(&seen[1], "r", "n1", DigestAlgorithm::Md5));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_third_401_is_returned_even_if_stale() {
    let (addr, log) = serve(|i, _| {
        challenge(&format!(
            r#"realm="r", nonce="n{i}", qop="auth", stale=true"#
        ))
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.auth = digest_auth();

    let (response, _) = completed(&req).await;
    assert_eq!(response.status, 401);
    assert_eq!(count(&log), 3, "at most 3 requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_same_origin_redirect_hop_gets_digest_for_its_uri() {
    let (addr, log) = serve(|_, req| {
        let ok = digest_ok(req, "r", "n1", DigestAlgorithm::Md5);
        match (req.path(), ok) {
            ("/a", true) => reply(302, &[("Location", "/b")], ""),
            ("/b", true) => reply(200, &[], "b"),
            _ => challenge(r#"realm="r", nonce="n1", qop="auth""#),
        }
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/a"));
    req.auth = digest_auth();

    let (response, sent) = completed(&req).await;
    assert_eq!(response.status, 200);
    assert_eq!(response.url, format!("http://{addr}/b"));
    let last = requests(&log).pop().unwrap();
    assert_eq!(last.path(), "/b");
    assert!(digest_ok(&last, "r", "n1", DigestAlgorithm::Md5));
    assert!(sent_values(&sent, "authorization")[0].contains(r#"uri="/b""#));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_cross_origin_redirect_drops_digest_and_auth_headers() {
    let (other, other_log) = serve(|_, _| challenge(r#"realm="r", nonce="n9", qop="auth""#)).await;
    let location = format!("http://{other}/land");
    let (addr, _) = serve(move |_, req| {
        if digest_ok(req, "r", "n1", DigestAlgorithm::Md5) {
            reply(302, &[("Location", &location)], "")
        } else {
            challenge(r#"realm="r", nonce="n1", qop="auth""#)
        }
    })
    .await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.auth = digest_auth();
    req.headers = vec![
        header("X-Token", "t", HeaderOriginKind::Auth),
        header("Cookie", "c=1", HeaderOriginKind::Request),
        header(
            "Proxy-Authorization",
            "Basic abc",
            HeaderOriginKind::Request,
        ),
        header("X-Keep", "k", HeaderOriginKind::Request),
    ];

    let (response, sent) = completed(&req).await;
    assert_eq!(response.status, 401, "no Digest answer on the other origin");
    assert_eq!(count(&other_log), 1);
    let landed = &requests(&other_log)[0];
    for name in ["authorization", "x-token", "cookie", "proxy-authorization"] {
        assert!(landed.all(name).is_empty(), "{name} leaked cross-origin");
    }
    assert_eq!(landed.all("x-keep"), ["k"]);
    assert!(
        sent.headers
            .iter()
            .all(|h| h.origin.kind != HeaderOriginKind::Auth),
        "no auth-origin row on the cross-origin hop"
    );
}

// ---------------------------------------------------------------- SigV4 verification

/// 2023-11-14T22:13:20Z.
fn signing_time() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

const AMZ_DATE: &str = "20231114T221320Z";
const CREDENTIAL: &str = "AKID/20231114/us-east-1/execute-api/aws4_request";

fn sigv4_auth(add_to: AuthPlacement, session_token: Option<&str>) -> WireAuth {
    WireAuth::AwsSigV4 {
        access_key: "AKID".into(),
        secret_key: "SECRET".into(),
        session_token: session_token.map(str::to_owned),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to,
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let suite = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256
        .tls13()
        .unwrap();
    let hash = suite.common.hash_provider.hash(data);
    hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn decode(s: &str) -> String {
    url::form_urlencoded::parse(format!("v={s}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

/// The SigV4 signature of `req`, recomputed with `sigv4::sign` from the received
/// method, Host, target, signed headers and body bytes; `Err` explains a mismatch.
fn sigv4_check(req: &Req, add_to: AuthPlacement, token: Option<&str>) -> Result<(), String> {
    let host = req.header("host").ok_or("no Host")?;
    let (path, query) = req.target.split_once('?').unwrap_or((&req.target, ""));
    let (signed, signature, rest_query) = match add_to {
        AuthPlacement::Header => {
            let value = req.header("authorization").ok_or("no Authorization")?;
            let rest = value
                .strip_prefix("AWS4-HMAC-SHA256 ")
                .ok_or("not AWS4-HMAC-SHA256")?;
            let p = auth_params(rest);
            if p.get("credential").map(String::as_str) != Some(CREDENTIAL) {
                return Err(format!("credential {:?}", p.get("credential")));
            }
            if req.header("x-amz-date") != Some(AMZ_DATE) {
                return Err(format!("X-Amz-Date {:?}", req.header("x-amz-date")));
            }
            let signed = p.get("signedheaders").cloned().unwrap_or_default();
            let signature = p.get("signature").cloned().unwrap_or_default();
            (signed, signature, query.to_owned())
        }
        AuthPlacement::Query => {
            let mut amz = HashMap::new();
            let mut rest = Vec::new();
            for part in query.split('&').filter(|p| !p.is_empty()) {
                let (n, v) = part.split_once('=').unwrap_or((part, ""));
                if n.starts_with("X-Amz-") {
                    amz.insert(n.to_owned(), decode(v));
                } else {
                    rest.push(part);
                }
            }
            if amz.get("X-Amz-Credential").map(String::as_str) != Some(CREDENTIAL) {
                return Err(format!("credential {:?}", amz.get("X-Amz-Credential")));
            }
            if amz.get("X-Amz-Date").map(String::as_str) != Some(AMZ_DATE) {
                return Err(format!("X-Amz-Date {:?}", amz.get("X-Amz-Date")));
            }
            if token.is_some() && amz.get("X-Amz-Security-Token").map(String::as_str) != token {
                return Err("X-Amz-Security-Token missing".into());
            }
            let signed = amz.get("X-Amz-SignedHeaders").cloned().unwrap_or_default();
            let signature = amz.get("X-Amz-Signature").cloned().unwrap_or_default();
            (signed, signature, rest.join("&"))
        }
    };
    let names: Vec<&str> = signed.split(';').collect();
    if !names.contains(&"host") {
        return Err(format!("host not signed: {signed}"));
    }
    if add_to == AuthPlacement::Header && !names.contains(&"x-amz-date") {
        return Err(format!("x-amz-date not signed: {signed}"));
    }
    if let (Some(token), AuthPlacement::Header) = (token, add_to) {
        if !names.contains(&"x-amz-security-token") {
            return Err(format!("token not signed: {signed}"));
        }
        if req.header("x-amz-security-token") != Some(token) {
            return Err("X-Amz-Security-Token missing".into());
        }
    }
    // The signer adds these itself.
    let added = ["host", "x-amz-date", "x-amz-security-token"];
    let headers = req
        .headers
        .iter()
        .filter(|(n, _)| {
            let n = n.to_ascii_lowercase();
            names.contains(&n.as_str()) && !added.contains(&n.as_str())
        })
        .cloned()
        .collect();
    let mut url = format!("http://{host}{path}");
    if !rest_query.is_empty() {
        url.push('?');
        url.push_str(&rest_query);
    }
    let input = SigV4Input {
        method: req.method.clone(),
        url: Url::parse(&url).map_err(|e| e.to_string())?,
        headers,
        body_sha256: sha256_hex(&req.body),
        access_key: "AKID".into(),
        secret_key: "SECRET".into(),
        session_token: token.map(str::to_owned),
        region: "us-east-1".into(),
        service: "execute-api".into(),
        add_to,
    };
    let expected = sigv4::sign(&input, signing_time()).map_err(|e| e.to_string())?;
    if expected.signature != signature {
        return Err(format!("signature {signature} != {}", expected.signature));
    }
    if signature.len() != 64 || !signature.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("signature not 64 hex: {signature}"));
    }
    Ok(())
}

/// A server answering 200 when the request is correctly signed, 403 + reason otherwise.
async fn sigv4_server(add_to: AuthPlacement, token: Option<&'static str>) -> (SocketAddr, Log) {
    serve(move |_, req| match sigv4_check(req, add_to, token) {
        Ok(()) => reply(200, &[], "signed"),
        Err(why) => reply(403, &[], &why),
    })
    .await
}

fn body_text(response: &Response) -> String {
    match &response.body {
        sendrook_model::ResponseBody::Memory(b) => String::from_utf8_lossy(b).into_owned(),
        sendrook_model::ResponseBody::File(p) => p.display().to_string(),
    }
}

async fn assert_signed(req: &ResolvedRequest) -> SentRequest {
    let (response, sent) = completed(req).await;
    assert_eq!(response.status, 200, "server: {}", body_text(&response));
    sent
}

// ---------------------------------------------------------------- AC-13 SigV4

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_sigv4_header_verifies_on_server() {
    let (addr, log) = sigv4_server(AuthPlacement::Header, None).await;
    let mut req = resolved("GET", &format!("http://{addr}/stage/items?b=2&a=1"));
    req.headers = vec![header("X-Custom", "v", HeaderOriginKind::Request)];
    req.auth = sigv4_auth(AuthPlacement::Header, None);

    let sent = assert_signed(&req).await;
    let auth = sent_values(&sent, "authorization").join("");
    assert!(
        auth.starts_with(&format!(
            "AWS4-HMAC-SHA256 Credential={CREDENTIAL}, SignedHeaders="
        )),
        "{auth}"
    );
    assert_eq!(sent_values(&sent, "x-amz-date"), [AMZ_DATE]);
    assert_eq!(count(&log), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_sigv4_session_token_is_signed() {
    let (addr, _) = sigv4_server(AuthPlacement::Header, Some("TOKEN")).await;
    let mut req = resolved("POST", &format!("http://{addr}/p"));
    req.body = ResolvedBody::Raw {
        lang: RawLang::Json,
        text: r#"{"a":1}"#.into(),
    };
    req.auth = sigv4_auth(AuthPlacement::Header, Some("TOKEN"));

    let sent = assert_signed(&req).await;
    assert_eq!(sent_values(&sent, "x-amz-security-token"), ["TOKEN"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_sigv4_query_verifies_on_server() {
    let (addr, log) = sigv4_server(AuthPlacement::Query, None).await;
    let mut req = resolved("GET", &format!("http://{addr}/p?x=1"));
    req.params = vec![("q".into(), "a b".into())];
    req.auth = sigv4_auth(AuthPlacement::Query, None);

    let sent = assert_signed(&req).await;
    assert!(sent.url.contains("X-Amz-Signature="), "{}", sent.url);
    assert!(sent_values(&sent, "authorization").is_empty());
    assert!(requests(&log)[0].target.contains("X-Amz-Signature="));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_sigv4_signs_multipart_with_random_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.bin");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&[0, 159, 146, 150, 255])
        .unwrap();
    let (addr, log) = sigv4_server(AuthPlacement::Header, None).await;
    let mut req = resolved("POST", &format!("http://{addr}/upload"));
    req.body = ResolvedBody::Multipart(vec![
        ResolvedPart {
            name: "t".into(),
            value: ResolvedPartValue::Text("hello".into()),
        },
        ResolvedPart {
            name: "f".into(),
            value: ResolvedPartValue::File {
                path,
                file_name: "a.bin".into(),
                content_type: None,
            },
        },
    ]);
    req.auth = sigv4_auth(AuthPlacement::Header, None);

    assert_signed(&req).await;
    assert!(requests(&log)[0].body.windows(5).any(|w| w == b"hello"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_sigv4_signs_binary_file_body() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blob");
    std::fs::write(&path, [0u8, 1, 2, 254, 255, 13, 10]).unwrap();
    let (addr, log) = sigv4_server(AuthPlacement::Header, None).await;
    let mut req = resolved("PUT", &format!("http://{addr}/blob"));
    req.body = ResolvedBody::Binary(path);
    req.auth = sigv4_auth(AuthPlacement::Header, None);

    assert_signed(&req).await;
    assert_eq!(requests(&log)[0].body, [0u8, 1, 2, 254, 255, 13, 10]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_sigv4_resigns_each_same_origin_hop() {
    let (addr, log) =
        serve(
            |_, req| match (req.path(), sigv4_check(req, AuthPlacement::Header, None)) {
                (_, Err(why)) => reply(403, &[], &why),
                ("/a", Ok(())) => reply(302, &[("Location", "/b?z=9")], ""),
                (_, Ok(())) => reply(200, &[], "signed"),
            },
        )
        .await;
    let mut req = resolved("GET", &format!("http://{addr}/a"));
    req.auth = sigv4_auth(AuthPlacement::Header, None);

    assert_signed(&req).await;
    let seen = requests(&log);
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].target, "/b?z=9");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_cross_origin_redirect_is_not_sigv4_signed() {
    let (other, other_log) = serve(|_, _| reply(200, &[], "landed")).await;
    let location = format!("http://{other}/land");
    let (addr, _) = serve(move |_, _| reply(307, &[("Location", &location)], "")).await;
    let mut req = resolved("GET", &format!("http://{addr}/p"));
    req.headers = vec![header("X-Token", "t", HeaderOriginKind::Auth)];
    req.auth = sigv4_auth(AuthPlacement::Header, Some("TOKEN"));

    let (response, _) = completed(&req).await;
    assert_eq!(body_text(&response), "landed");
    let landed = &requests(&other_log)[0];
    for name in [
        "authorization",
        "x-amz-date",
        "x-amz-security-token",
        "x-token",
    ] {
        assert!(landed.all(name).is_empty(), "{name} leaked cross-origin");
    }
    assert!(!landed.target.contains("X-Amz-"));
}
