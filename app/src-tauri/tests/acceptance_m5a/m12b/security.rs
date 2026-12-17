//! The gates of server A in front of the protocol: `Host`, `Origin`, Bearer token, body
//! size, in that order; no CORS headers; no OAuth metadata.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-08.a | `ac08_a_only_loopback_hosts_on_the_port_pass` |
//! | AC-08.b | `ac08_b_only_absent_or_loopback_origins_pass` |
//! | AC-08.c | `ac08_c_no_answer_carries_cors_headers` |
//! | AC-08.d | `ac08_d_no_oauth_resource_metadata` |
//! | AC-08.e | `ac08_e_host_and_origin_are_checked_before_the_token` |
//! | AC-09.a | `ac09_a_wrong_or_missing_bearer_is_401_without_the_token` |
//! | AC-09.b | `ac09_b_rejected_requests_reach_no_tool` |
//! | AC-09.c | `ac09_c_right_bearer_passes` |
//! | AC-09.d | `ac09_d_body_over_16_mib_is_413` |
//!
//! Elsewhere: AC-08.f (header read timeout under a paused clock: lib `listen::`).

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::support::{Fx, Req, Resp, WAIT, parse};

fn list(fx: &Fx) -> Req {
    fx.modern("tools/list", json!({}))
}

async fn status(fx: &Fx, req: Req) -> u16 {
    let r = fx.send(req).await;
    r.status
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_only_loopback_hosts_on_the_port_pass() {
    let fx = Fx::start(vec![]).await;
    let p = fx.port;
    for (host, want) in [
        (format!("evil.example:{p}"), 403),
        (format!("localhost:{p}"), 200),
        (format!("[::1]:{p}"), 200),
        (format!("127.0.0.1:{p}"), 200),
        (format!("127.0.0.1:{}", p + 1), 403),
    ] {
        assert_eq!(
            status(&fx, list(&fx).set("Host", &host)).await,
            want,
            "{host}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_only_absent_or_loopback_origins_pass() {
    let fx = Fx::start(vec![]).await;
    for (origin, want) in [
        (Some("http://evil.example"), 403),
        (None, 200),
        (Some("http://127.0.0.1:3000"), 200),
        (Some("http://localhost"), 200),
        (Some("null"), 403),
    ] {
        let req = match origin {
            Some(o) => list(&fx).set("Origin", o),
            None => list(&fx).without("Origin"),
        };
        assert_eq!(status(&fx, req).await, want, "{origin:?}");
    }
}

/// Answers of every status the gates and the protocol give.
async fn every_status(fx: &Fx) -> Vec<Resp> {
    let p = fx.port;
    let mut out = Vec::new();
    for req in [
        list(fx),
        list(fx).set("Authorization", "Bearer x"),
        list(fx).set("Host", &format!("evil.example:{p}")),
        list(fx).set("Origin", "http://evil.example"),
        fx.modern("resources/list", json!({})),
        fx.req("GET", "/mcp"),
        fx.req("OPTIONS", "/mcp")
            .set("Origin", "http://localhost")
            .set("Access-Control-Request-Method", "POST"),
        list(fx).set("MCP-Protocol-Version", "2099-01-01"),
        fx.req("GET", "/.well-known/oauth-protected-resource"),
    ] {
        out.push(fx.send(req).await);
    }
    out.push(oversized(fx).await);
    let (r, sid) = fx.initialize("2025-06-18", "probe-client").await;
    out.push(r);
    let del = fx
        .req("DELETE", "/mcp")
        .set("Mcp-Session-Id", &sid.unwrap_or_default());
    out.push(fx.send(del).await);
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_no_answer_carries_cors_headers() {
    let fx = Fx::start(vec![]).await;
    let answers = every_status(&fx).await;
    let statuses: Vec<u16> = answers.iter().map(|r| r.status).collect();
    for want in [200, 401, 403, 404, 405, 413] {
        assert!(statuses.contains(&want), "no {want} in {statuses:?}");
    }
    for r in &answers {
        assert!(
            !(r.headers.iter()).any(|(n, _)| n.to_ascii_lowercase().starts_with("access-control-")),
            "{}: {:?}",
            r.status,
            r.headers
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_no_oauth_resource_metadata() {
    let fx = Fx::start(vec![]).await;
    let path = "/.well-known/oauth-protected-resource";
    assert_eq!(status(&fx, fx.req("GET", path)).await, 404);
    let bare = status(&fx, fx.req("GET", path).without("Authorization")).await;
    assert!(bare == 404 || bare == 401, "{bare}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_host_and_origin_are_checked_before_the_token() {
    let fx = Fx::start(vec![]).await;
    let host = list(&fx)
        .without("Authorization")
        .set("Host", &format!("evil.example:{}", fx.port));
    assert_eq!(status(&fx, host).await, 403);
    let origin = list(&fx)
        .without("Authorization")
        .set("Origin", "http://evil.example");
    assert_eq!(status(&fx, origin).await, 403);
}

/// The token with its last character changed.
fn altered(token: &str) -> String {
    let mut t = token.to_owned();
    let last = t.pop().unwrap();
    t.push(if last == 'A' { 'B' } else { 'A' });
    t
}

fn bad_auths(fx: &Fx) -> Vec<Req> {
    let call = || {
        fx.modern(
            "tools/call",
            json!({"name": "send_request", "arguments": fx.on_w(fx.w.post_json)}),
        )
    };
    let mut reqs = vec![call().without("Authorization")];
    for auth in [
        "Bearer x".to_owned(),
        "Basic dXNlcjpwYXNz".to_owned(),
        format!("Bearer {}", altered(&fx.token)),
    ] {
        reqs.push(call().set("Authorization", &auth));
    }
    reqs
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_wrong_or_missing_bearer_is_401_without_the_token() {
    let fx = Fx::start(vec![]).await;
    for req in bad_auths(&fx) {
        let auth = req.headers.clone();
        let r = fx.send(req).await;
        assert_eq!(r.status, 401, "{auth:?}");
        assert_eq!(r.header("www-authenticate"), Some("Bearer"), "{auth:?}");
        assert!(!r.text().contains(&fx.token), "{}", r.text());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_rejected_requests_reach_no_tool() {
    let fx = Fx::start(vec![]).await;
    let client = fx.server.status().client;
    for req in bad_auths(&fx) {
        assert_eq!(fx.send(req).await.status, 401);
    }
    assert!(
        fx.server.activity().is_empty(),
        "{:?}",
        fx.server.activity()
    );
    assert_eq!(fx.server.status().client, client);
    assert!(fx.k.asks().is_empty());
    assert_eq!(fx.s.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_right_bearer_passes() {
    let fx = Fx::start(vec![]).await;
    let req = list(&fx).set("Authorization", &format!("Bearer {}", fx.token));
    assert_eq!(status(&fx, req).await, 200);
}

/// A `tools/call` of `list_workspaces` padded to 16 MiB + 1 byte; the server may answer
/// before reading it all.
async fn oversized(fx: &Fx) -> Resp {
    let head = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_workspaces","arguments":{},"pad":""#;
    let tail = r#""}}"#;
    let size = 16 * 1024 * 1024 + 1;
    let mut body = head.as_bytes().to_vec();
    body.resize(size - tail.len(), b'x');
    body.extend_from_slice(tail.as_bytes());
    assert_eq!(body.len(), size);
    let req = fx
        .post(&json!({}))
        .set("MCP-Protocol-Version", "2026-07-28")
        .body(body);
    let mut tcp = TcpStream::connect(("127.0.0.1", fx.port)).await.unwrap();
    let (mut rd, mut wr) = tcp.split();
    let bytes = req.bytes();
    let write = async {
        let _ = wr.write_all(&bytes).await;
    };
    let mut raw = Vec::new();
    let read = rd.read_to_end(&mut raw);
    let (_, read) = tokio::time::timeout(WAIT * 4, async { tokio::join!(write, read) })
        .await
        .expect("answer in time");
    if read.is_err() {
        assert!(!raw.is_empty(), "no answer: {read:?}");
    }
    parse(&raw)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_body_over_16_mib_is_413() {
    let fx = Fx::start(vec![]).await;
    let r = oversized(&fx).await;
    assert_eq!(r.status, 413, "{:?}", r.headers);
    assert!(fx.server.activity().is_empty());
}
