//! AC-08: `sendrook_http::send_streaming`; AC-09: the SSE parser `sendrook_http::sse`.

use std::sync::Arc;
use std::time::Instant;

use proptest::prelude::*;
use sendrook_engine::CancellationToken;
use sendrook_http::sse::{Parser, SseEvent};
use sendrook_http::{CookieJar, SendOptions, Streamed, send_streaming};

use super::support::*;

/// The bytes `/sse/prices` writes on its first connection.
const PRICES_1: &[u8] = b"\xEF\xBB\xBF: keep-alive\r\nevent: price\nid: 1\ndata: {\"symbol\":\"BTC\",\"value\":1}\n\nretry: 200\r\n\r\nid: 2\rdata: a\rdata: b\r\rdata: tail";

fn at(srv: &SseServer, path: &str, headers: &[(&str, &str)]) -> sendrook_model::ResolvedRequest {
    resolved("GET", &format!("{}{path}", srv.base), headers)
}

fn ok(r: Result<Streamed, sendrook_http::HttpError>) -> Streamed {
    match r {
        Ok(s) => s,
        Err(e) => panic!("stream failed: {} {:?}", e.code(), e.args()),
    }
}

/// Every remaining chunk, concatenated, until the channel ends (≤ 5 s).
async fn rest(s: &mut Streamed) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        match tokio::time::timeout(WAIT, s.chunks.recv())
            .await
            .expect("stream did not end within 5 s")
        {
            Some(Ok(chunk)) => out.extend_from_slice(&chunk),
            Some(Err(e)) => panic!("chunk error {}", e.code()),
            None => return out,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_head_then_first_event_before_the_server_wait_ends() {
    let srv = sse_server().await;
    let mut s = ok(send_streaming(
        &at(&srv, "/sse/prices", &[]),
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await);
    assert_eq!(s.head.status, 200);
    assert!(
        s.head
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v == "text/event-stream"),
        "{:?}",
        s.head.headers
    );
    let mut got = Vec::new();
    while !String::from_utf8_lossy(&got).contains("event: price") {
        let chunk = tokio::time::timeout(WAIT, s.chunks.recv())
            .await
            .unwrap()
            .expect("stream ended early")
            .unwrap();
        got.extend_from_slice(&chunk);
    }
    assert!(
        !srv.waited(),
        "the first event came only after the 300 ms wait"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_chunks_in_order_until_the_server_closes() {
    let srv = sse_server().await;
    let mut s = ok(send_streaming(
        &at(&srv, "/sse/prices", &[]),
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await);
    assert_eq!(rest(&mut s).await, PRICES_1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_automatic_accept_headers_and_override() {
    let srv = sse_server().await;
    let mut s = ok(send_streaming(
        &at(&srv, "/sse/prices", &[]),
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await);
    rest(&mut s).await;
    let hit = &srv.on("/sse/prices")[0];
    assert_eq!(hit.header_all("Accept"), ["text/event-stream"]);
    assert_eq!(hit.header_all("Accept-Encoding"), ["identity"]);

    let mut s = ok(send_streaming(
        &at(&srv, "/sse/gzip", &[("Accept-Encoding", "gzip")]),
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await);
    rest(&mut s).await;
    assert_eq!(
        srv.on("/sse/gzip")[0].header_all("Accept-Encoding"),
        ["gzip"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_redirect_followed_with_cookie_of_the_first_hop() {
    let srv = sse_server().await;
    let jar = Arc::new(CookieJar::new());
    let opts = SendOptions {
        cookies: Some(jar.clone()),
        ..SendOptions::default()
    };
    let mut s =
        ok(send_streaming(&at(&srv, "/sse/302", &[]), &opts, CancellationToken::new()).await);
    assert_eq!(s.head.status, 200);
    assert_eq!(rest(&mut s).await, PRICES_1);
    let hit = &srv.on("/sse/prices")[0];
    assert!(
        hit.header("Cookie").unwrap_or_default().contains("hop=1"),
        "{hit:?}"
    );
    let value = jar
        .header_value(&url::Url::parse(&srv.base).unwrap())
        .unwrap_or_default();
    assert!(value.contains("hop=1"), "{value}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_cancel_mid_stream_closes_channel_and_connection() {
    let srv = sse_server().await;
    let cancel = CancellationToken::new();
    let mut s = ok(send_streaming(
        &at(&srv, "/sse/hold", &[]),
        &SendOptions::default(),
        cancel.clone(),
    )
    .await);
    let first = tokio::time::timeout(WAIT, s.chunks.recv())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("data: x"));
    let fired = Instant::now();
    cancel.cancel();
    loop {
        match tokio::time::timeout(CANCEL_MAX, s.chunks.recv())
            .await
            .expect("channel still open 1 s after cancel")
        {
            None => break,
            Some(_) => continue,
        }
    }
    assert!(fired.elapsed() <= CANCEL_MAX);
    while srv.hold_closed().is_none() {
        assert!(
            fired.elapsed() <= CANCEL_MAX,
            "server did not see the close"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_f_timeout_bounds_only_the_head() {
    let srv = sse_server().await;
    let mut quiet = at(&srv, "/sse/quiet", &[]);
    quiet.settings.timeout_ms = 500;
    let mut s = ok(send_streaming(&quiet, &SendOptions::default(), CancellationToken::new()).await);
    let body = rest(&mut s).await;
    assert!(String::from_utf8_lossy(&body).contains("data: late"));

    let mut slow = at(&srv, "/sse/slow-head", &[]);
    slow.settings.timeout_ms = 500;
    let r = send_streaming(&slow, &SendOptions::default(), CancellationToken::new()).await;
    let (code, _) = http_err(r);
    assert_eq!(code, "http.timeout");
}

// ---------------------------------------------------------------- parser

fn event(event: &str, data: &str, id: Option<&str>) -> SseEvent {
    SseEvent::Event {
        event: event.into(),
        data: data.into(),
        id: id.map(str::to_owned),
    }
}

fn parse_all(bytes: &[u8]) -> Vec<SseEvent> {
    let mut p = Parser::new();
    let mut out = p.push(bytes);
    out.extend(p.finish());
    out
}

#[test]
fn ac09_a_bom_dropped_and_comment() {
    let mut p = Parser::new();
    assert_eq!(
        p.push("\u{FEFF}: keep-alive\r\n".as_bytes()),
        [SseEvent::Comment("keep-alive".into())]
    );
}

#[test]
fn ac09_b_named_event_with_id() {
    let mut p = Parser::new();
    assert_eq!(
        p.push(b"event: price\nid: 1\ndata: {\"symbol\":\"BTC\",\"value\":1}\n\n"),
        [event(
            "price",
            "{\"symbol\":\"BTC\",\"value\":1}",
            Some("1")
        )]
    );
    assert_eq!(p.last_event_id(), Some("1"));
}

#[test]
fn ac09_c_cr_line_ends_and_joined_data() {
    let mut p = Parser::new();
    assert_eq!(
        p.push(b"id: 2\rdata: a\rdata: b\r\r"),
        [event("message", "a\nb", Some("2"))]
    );
}

#[test]
fn ac09_d_retry_id_and_single_space_rules() {
    let mut p = Parser::new();
    assert_eq!(p.push(b"retry: 200\r\n\r\n"), [SseEvent::Retry(200)]);
    assert_eq!(p.push(b"retry: 2s\n\n"), []);

    let mut p = Parser::new();
    assert_eq!(
        p.push(b"id: 1\ndata: x\n\n"),
        [event("message", "x", Some("1"))]
    );
    assert_eq!(
        p.push(b"id: a\0b\ndata: y\n\n"),
        [event("message", "y", Some("1"))]
    );
    assert_eq!(p.last_event_id(), Some("1"));

    assert_eq!(parse_all(b"data:x\n\n"), [event("message", "x", None)]);
    assert_eq!(parse_all(b"data:  x\n\n"), [event("message", " x", None)]);
}

#[test]
fn ac09_e_empty_data_and_unfinished_event_not_dispatched() {
    assert_eq!(parse_all(b"data:\n\n"), []);
    let mut p = Parser::new();
    assert_eq!(p.push(b"data: tail"), []);
    assert_eq!(p.finish(), []);
}

proptest! {
    #[test]
    fn ac09_f_any_split_gives_the_same_events(
        cuts in proptest::collection::vec(0..PRICES_1.len() + 30, 0..12)
    ) {
        let stream: Vec<u8> = [PRICES_1, b"\n\ndata: x\r\n\r\n".as_slice()].concat();
        let whole = parse_all(&stream);
        let mut cuts: Vec<usize> = cuts.into_iter().map(|c| c.min(stream.len())).collect();
        cuts.sort_unstable();
        let mut p = Parser::new();
        let mut got = Vec::new();
        let mut from = 0;
        for c in cuts {
            got.extend(p.push(&stream[from..c]));
            from = c;
        }
        got.extend(p.push(&stream[from..]));
        got.extend(p.finish());
        prop_assert_eq!(got, whole);
    }
}

#[test]
fn ac09_f_split_between_cr_and_lf() {
    let stream = b"data: a\r\n\r\ndata: b\r\n\r\n";
    let whole = parse_all(stream);
    assert_eq!(whole.len(), 2);
    for i in 0..stream.len() {
        let mut p = Parser::new();
        let mut got = p.push(&stream[..i]);
        got.extend(p.push(&stream[i..]));
        got.extend(p.finish());
        assert_eq!(got, whole, "cut at {i}");
    }
}
