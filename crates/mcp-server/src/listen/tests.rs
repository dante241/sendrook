//! Tests of the `listen` module: Host, Origin, Bearer and size checks over raw HTTP to
//! server A′, the header-read timeout and cancel on disconnect.

use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::Ordering;
use std::time::Duration;

use regex::Regex;
use serde_json::json;
use tokio::net::TcpStream;

use crate::HEADER_READ_TIMEOUT;
use crate::service::tests::{Reply, server_a, write_request};

const MAX_BODY: usize = 16 * 1024 * 1024;

#[tokio::test]
async fn ac08_a_host_must_be_loopback_with_the_port() {
    let a = server_a().await;
    let p = a.addr.port();
    let cases = [
        (format!("evil.example:{p}"), 403),
        (format!("localhost:{p}"), 200),
        (format!("[::1]:{p}"), 200),
        (format!("127.0.0.1:{p}"), 200),
        (format!("127.0.0.1:{}", p + 1), 403),
    ];
    for (host, status) in cases {
        let reply = a.list(&[("Host", host.as_str())]).await;
        assert_eq!(reply.status, status, "Host: {host}");
    }
}

#[tokio::test]
async fn ac08_b_origin_absent_or_loopback() {
    let a = server_a().await;
    let cases = [
        ("http://evil.example", 403),
        ("", 200),
        ("http://127.0.0.1:3000", 200),
        ("http://localhost", 200),
        ("null", 403),
    ];
    for (origin, status) in cases {
        let reply = a.list(&[("Origin", origin)]).await;
        assert_eq!(reply.status, status, "Origin: {origin:?}");
    }
}

#[tokio::test]
async fn ac08_c_no_response_has_access_control_headers() {
    let a = server_a().await;
    let big = vec![b' '; MAX_BODY + 1];
    let replies: Vec<Reply> = vec![
        a.list(&[]).await,
        a.list(&[("Authorization", "")]).await,
        a.list(&[("Host", "evil.example")]).await,
        a.raw("GET", "/.well-known/oauth-protected-resource", &[], b"")
            .await,
        a.raw("POST", "/mcp", &[], &big).await,
    ];
    let statuses: Vec<u16> = replies.iter().map(|r| r.status).collect();
    assert_eq!(statuses, [200, 401, 403, 404, 413]);
    for reply in &replies {
        for (name, _) in &reply.headers {
            assert!(
                !name.to_ascii_lowercase().starts_with("access-control-"),
                "{} has {name}",
                reply.status
            );
        }
    }
}

#[tokio::test]
async fn ac08_d_well_known_is_never_200() {
    let a = server_a().await;
    let path = "/.well-known/oauth-protected-resource";
    assert_eq!(a.raw("GET", path, &[], b"").await.status, 404);
    let anonymous = a.raw("GET", path, &[("Authorization", "")], b"").await;
    assert!(
        [401, 404].contains(&anonymous.status),
        "{}",
        anonymous.status
    );
}

#[tokio::test]
async fn ac08_e_host_and_origin_are_checked_before_the_bearer() {
    let a = server_a().await;
    let p = a.addr.port();
    let host = format!("evil.example:{p}");
    let bad_host = a
        .list(&[("Host", host.as_str()), ("Authorization", "")])
        .await;
    assert_eq!(bad_host.status, 403);
    let bad_origin = a
        .list(&[("Origin", "http://evil.example"), ("Authorization", "")])
        .await;
    assert_eq!(bad_origin.status, 403);
}

#[tokio::test]
async fn ac08_f_unfinished_head_is_closed_after_header_read_timeout() {
    assert_eq!(HEADER_READ_TIMEOUT, Duration::from_secs(30));
    let a = server_a().await;
    let mut stream = std::net::TcpStream::connect(a.addr).unwrap();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n",
        a.addr.port()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.set_nonblocking(true).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(29)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    let mut buf = [0u8; 256];
    match stream.read(&mut buf) {
        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
        other => panic!("closed before the timeout: {other:?}"),
    }
    tokio::time::advance(Duration::from_secs(2)).await;
    let mut closed = false;
    let mut got = Vec::new();
    for _ in 0..200 {
        tokio::task::yield_now().await;
        match stream.read(&mut buf) {
            Ok(0) => {
                closed = true;
                break;
            }
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => {
                closed = true;
                break;
            }
        }
    }
    assert!(closed, "connection still open after the timeout");
    assert!(!String::from_utf8_lossy(&got).contains(" 200 "));
}

#[tokio::test]
async fn ac09_a_wrong_authorization_is_401_with_bearer_challenge() {
    let a = server_a().await;
    let mut changed = a.token.clone();
    let last = changed.pop().unwrap();
    changed.push(if last == 'A' { 'B' } else { 'A' });
    let one_off = format!("Bearer {changed}");
    let prefix = format!("Bearer {}", &a.token[..a.token.len() - 1]);
    for auth in [
        "",
        "Bearer x",
        "Bearer ",
        "Basic dXNlcjpwYXNz",
        one_off.as_str(),
        prefix.as_str(),
    ] {
        let reply = a.list(&[("Authorization", auth)]).await;
        assert_eq!(reply.status, 401, "Authorization: {auth:?}");
        assert_eq!(reply.header("www-authenticate"), Some("Bearer"), "{auth:?}");
        assert!(!String::from_utf8_lossy(&reply.body).contains(&a.token));
    }
}

#[tokio::test]
async fn ac08_g_rejected_request_is_answered_before_its_body_arrives() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let a = server_a().await;
    let mut stream = TcpStream::connect(a.addr).await.unwrap();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://evil.example\r\n\
         Authorization: Bearer {}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n",
        a.addr.port(),
        a.token,
        1024 * 1024
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&[b' '; 1024]).await.unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 512];
    tokio::time::timeout(Duration::from_secs(2), async {
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).await.unwrap();
            assert_ne!(n, 0, "closed without an answer");
            got.extend_from_slice(&buf[..n]);
        }
    })
    .await
    .expect("answered before the whole body was sent");
    let text = String::from_utf8_lossy(&got);
    assert!(text.starts_with("HTTP/1.1 403 "), "{text}");
    assert!(a.fake.calls().is_empty());
}

#[tokio::test]
async fn ac09_b_rejected_requests_reach_no_tool() {
    let a = server_a().await;
    assert_eq!(a.list(&[]).await.status, 200);
    let client = a.server.status().client;
    for auth in ["", "Bearer x", "Basic dXNlcjpwYXNz"] {
        let reply = a
            .modern(
                "tools/call",
                json!({"name": "list_collections", "arguments": {}}),
                "intruder",
                &[("Authorization", auth)],
            )
            .await;
        assert_eq!(reply.status, 401);
    }
    assert!(a.server.activity().is_empty());
    assert_eq!(a.server.status().client, client);
    assert!(a.fake.calls().is_empty());
}

#[tokio::test]
async fn ac09_c_right_bearer_is_200() {
    let a = server_a().await;
    let reply = a.list(&[]).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json()["result"]["tools"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn ac09_d_body_over_max_message_bytes_is_413() {
    let a = server_a().await;
    let big = vec![b' '; MAX_BODY + 1];
    let reply = a.raw("POST", "/mcp", &[], &big).await;
    assert_eq!(reply.status, 413);
    assert!(a.fake.calls().is_empty());
    assert!(a.server.activity().is_empty());
}

#[tokio::test]
async fn ac10_d_reset_token_applies_at_once_without_restart() {
    let a = server_a().await;
    let old = a.token.clone();
    let new = a.server.reset_token().await.unwrap();
    assert_ne!(new, old);
    assert_eq!(a.server.token().await.unwrap(), new);
    let old_auth = format!("Bearer {old}");
    let new_auth = format!("Bearer {new}");
    assert_eq!(
        a.list(&[("Authorization", old_auth.as_str())]).await.status,
        401
    );
    assert_eq!(
        a.list(&[("Authorization", new_auth.as_str())]).await.status,
        200
    );
    assert_eq!(a.server.status().addr, Some(a.addr.to_string()));
}

#[tokio::test]
async fn ac04_b_initialize_session_ids_are_random_hex() {
    let a = server_a().await;
    let hex = Regex::new("^[0-9a-f]{32}$").unwrap();
    let first = a.initialize("2025-11-25", "probe-client").await;
    let second = a.initialize("2025-11-25", "probe-client").await;
    assert_eq!((first.status, second.status), (200, 200));
    let s1 = first.header("mcp-session-id").unwrap();
    let s2 = second.header("mcp-session-id").unwrap();
    assert!(hex.is_match(s1), "{s1}");
    assert!(hex.is_match(s2), "{s2}");
    assert_ne!(s1, s2);
}

#[tokio::test]
async fn ac18_d_closing_the_connection_cancels_the_pending_call() {
    let a = server_a().await;
    let mut stream = TcpStream::connect(a.addr).await.unwrap();
    let params = json!({"name": "send_request", "arguments": {}});
    let body = crate::service::tests::modern_body(1, "tools/call", params, "probe-client");
    let headers = [
        ("MCP-Protocol-Version", crate::service::tests::MODERN),
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", "send_request"),
    ];
    write_request(
        &mut stream,
        a.addr.port(),
        &a.token,
        "POST",
        "/mcp",
        &headers,
        &body,
    )
    .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !a
        .fake
        .calls()
        .iter()
        .any(|(tool, _)| tool == "send_request")
    {
        assert!(tokio::time::Instant::now() < deadline, "call never started");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!a.fake.cancelled.load(Ordering::SeqCst));
    drop(stream);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    while !a.fake.cancelled.load(Ordering::SeqCst) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "not cancelled within 1 s"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
