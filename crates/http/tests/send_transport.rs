//! Exact request bytes; response, sizes, timing, SentRequest; timeout, cancel,
//! connect/dns errors. Local servers only.

use crate::common;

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

// ---------------------------------------------------------------- WebSocket handshake

#[path = "send_transport/stream_connect.rs"]
mod stream_connect;
#[path = "send_transport/ws_connect.rs"]
mod ws_connect;

// `ErrorResponse` is the error type tungstenite's handshake callback must return.
#[allow(clippy::result_large_err)]
mod ws_upgrade {
    //! `connect_upgrade` over the crate's own h1 codec: handshake bytes, 101 checks,
    //! bytes read past the head, timeout and cancel. Servers use `accept_hdr_async`.

    use std::io;
    use std::net::SocketAddr;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll};
    use std::time::{Duration, Instant};

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use futures_util::{SinkExt, StreamExt};
    use sendrook_http::{HttpError, SendOptions, Upgraded, connect_upgrade};
    use sendrook_model::{HttpVersion, ResolvedRequest, WireAuth};
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
    use tokio::net::TcpListener;
    use tokio_tungstenite::WebSocketStream;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
    use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
    use tokio_tungstenite::tungstenite::protocol::Role;
    use tokio_util::sync::CancellationToken;

    use crate::common::{
        Recorded, captured_headers, headers, read_request, resolved, scripted_server, sent_pairs,
        split_head,
    };

    /// Records every byte read from `inner`, so tests see the exact handshake bytes.
    pub(crate) struct Tee<S> {
        inner: S,
        seen: Arc<Mutex<Vec<u8>>>,
    }

    impl<S: AsyncRead + Unpin> AsyncRead for Tee<S> {
        fn poll_read(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let this = self.get_mut();
            let before = buf.filled().len();
            let polled = Pin::new(&mut this.inner).poll_read(cx, buf);
            if let Poll::Ready(Ok(())) = &polled {
                (this.seen.lock().unwrap()).extend_from_slice(&buf.filled()[before..]);
            }
            polled
        }
    }

    impl<S: AsyncWrite + Unpin> AsyncWrite for Tee<S> {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            Pin::new(&mut self.get_mut().inner).poll_write(cx, buf)
        }
        fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.get_mut().inner).poll_flush(cx)
        }
        fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
        }
    }

    /// Answer by path: `/ws/404`, `/ws/302` (→ `/ws/chat`), `/ws/401` (Digest challenge)
    /// reject; `/ws/bad-accept` sends a wrong `Sec-WebSocket-Accept`; `/ws/bad-proto` picks
    /// `x.v9`; `/ws/cookie` sets `seen=101`; otherwise picks `chat.v2` when offered.
    fn respond(req: &Request, mut resp: Response) -> Result<Response, ErrorResponse> {
        let reject = |status: u16, header: Option<(&'static str, &'static str)>| {
            let mut out = ErrorResponse::new(None);
            *out.status_mut() = StatusCode::from_u16(status).unwrap();
            if let Some((name, value)) = header {
                out.headers_mut()
                    .insert(name, HeaderValue::from_static(value));
            }
            Err(out)
        };
        let set = |resp: &mut Response, name: &'static str, value: &'static str| {
            resp.headers_mut()
                .insert(name, HeaderValue::from_static(value));
        };
        match req.uri().path() {
            "/ws/404" => return reject(404, None),
            "/ws/302" => return reject(302, Some(("Location", "/ws/chat"))),
            "/ws/401" => {
                return reject(
                    401,
                    Some((
                        "WWW-Authenticate",
                        r#"Digest realm="ws", nonce="abc", qop="auth""#,
                    )),
                );
            }
            "/ws/bad-accept" => set(
                &mut resp,
                "Sec-WebSocket-Accept",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            ),
            "/ws/bad-proto" => set(&mut resp, "Sec-WebSocket-Protocol", "x.v9"),
            "/ws/cookie" => set(&mut resp, "Set-Cookie", "seen=101; Path=/"),
            _ => {
                let offered = req
                    .headers()
                    .get_all("sec-websocket-protocol")
                    .iter()
                    .filter_map(|v| v.to_str().ok())
                    .any(|v| v.split(',').any(|p| p.trim() == "chat.v2"));
                if offered {
                    set(&mut resp, "Sec-WebSocket-Protocol", "chat.v2");
                }
            }
        }
        Ok(resp)
    }

    /// Server side of one WebSocket connection: records the handshake request bytes in
    /// `recorded` (before replying), answers with `respond`; after a 101 on `/ws/late` it
    /// stays silent 800 ms then sends text `late`; the socket stays open until the client
    /// leaves.
    pub(crate) async fn serve_ws<S: AsyncRead + AsyncWrite + Unpin>(stream: S, recorded: Recorded) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let tee = Tee {
            inner: stream,
            seen: seen.clone(),
        };
        let log = seen.clone();
        let callback = move |req: &Request, resp: Response| {
            recorded.lock().unwrap().push(log.lock().unwrap().clone());
            respond(req, resp)
        };
        let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(tee, callback).await else {
            return;
        };
        let (request_line, _) = split_head(&seen.lock().unwrap().clone());
        if request_line.starts_with("GET /ws/late ") {
            tokio::time::sleep(Duration::from_millis(800)).await;
            let _ = ws.send(Message::Text("late".into())).await;
        }
        while let Some(Ok(_)) = ws.next().await {}
    }

    /// Plain-TCP WebSocket server (see `serve_ws`) accepting any number of connections.
    pub(crate) async fn ws_server() -> (SocketAddr, Recorded) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let recorded: Recorded = Arc::default();
        let log = recorded.clone();
        tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve_ws(tcp, log.clone()));
            }
        });
        (addr, recorded)
    }

    /// Unmasked server text frame `hello`.
    const FRAME: &[u8] = b"\x81\x05hello";

    /// Answers one handshake with a valid 101 and `FRAME` in the same write, then stays open.
    async fn frame_after_head_server() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(async move {
            let (mut tcp, _) = listener.accept().await.expect("accept");
            let raw = read_request(&mut tcp).await;
            let key = captured_headers(&raw)
                .into_iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("sec-websocket-key"))
                .map(|(_, v)| v)
                .expect("Sec-WebSocket-Key");
            let mut reply = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                derive_accept_key(key.as_bytes())
            )
            .into_bytes();
            reply.extend_from_slice(FRAME);
            tcp.write_all(&reply).await.expect("write 101 + frame");
            let mut sink = [0u8; 256];
            while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
        });
        addr
    }

    pub(crate) fn ws_get(url: &str) -> ResolvedRequest {
        resolved("GET", url)
    }

    pub(crate) async fn upgrade(
        req: &ResolvedRequest,
        opts: &SendOptions,
    ) -> Result<Upgraded, HttpError> {
        connect_upgrade(req, opts, CancellationToken::new()).await
    }

    pub(crate) fn upgraded(result: Result<Upgraded, HttpError>) -> Upgraded {
        match result {
            Ok(up) => up,
            Err(e) => panic!("unexpected error {}: {e}", e.code()),
        }
    }

    fn failed(result: Result<Upgraded, HttpError>) -> HttpError {
        match result {
            Ok(up) => panic!("expected an error, got status {}", up.head.status),
            Err(e) => e,
        }
    }

    /// Values of the header lines named `name` (any casing) of a raw request.
    pub(crate) fn values(raw: &[u8], name: &str) -> Vec<String> {
        captured_headers(raw)
            .into_iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
            .collect()
    }

    fn chat_request(addr: SocketAddr) -> ResolvedRequest {
        let mut req = ws_get(&format!("ws://{addr}/ws/chat?room=ops"));
        req.headers = headers(&[("X-Trace", "t1"), ("Sec-WebSocket-Protocol", "chat.v2")]);
        req
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_a_handshake_returns_101_head_and_wire_sent_request() {
        let (addr, requests) = ws_server().await;
        let up = upgraded(upgrade(&chat_request(addr), &SendOptions::default()).await);
        assert_eq!(up.head.status, 101);
        let raw = requests.lock().unwrap()[0].clone();
        let (request_line, _) = split_head(&raw);
        assert_eq!(request_line, "GET /ws/chat?room=ops HTTP/1.1");
        assert_eq!(up.sent.method, "GET");
        assert!(
            up.sent.url.ends_with("/ws/chat?room=ops"),
            "sent url {}",
            up.sent.url
        );
        assert_eq!(up.sent.version, HttpVersion::Http11);
        assert_eq!(sent_pairs(&up.sent), captured_headers(&raw));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_b_wire_keeps_user_order_and_casing_plus_rfc6455_headers() {
        let (addr, requests) = ws_server().await;
        upgraded(upgrade(&chat_request(addr), &SendOptions::default()).await);
        let raw = requests.lock().unwrap()[0].clone();
        let (_, lines) = split_head(&raw);
        let at = |line: &str| {
            lines
                .iter()
                .position(|l| l == line)
                .unwrap_or_else(|| panic!("{line:?} not in {lines:?}"))
        };
        assert!(at("X-Trace: t1") < at("Sec-WebSocket-Protocol: chat.v2"));
        assert_eq!(values(&raw, "Upgrade"), ["websocket"]);
        assert_eq!(values(&raw, "Connection"), ["Upgrade"]);
        assert_eq!(values(&raw, "Sec-WebSocket-Version"), ["13"]);
        let keys = values(&raw, "Sec-WebSocket-Key");
        assert_eq!(keys.len(), 1, "keys {keys:?}");
        assert_eq!(keys[0].len(), 24, "key {:?}", keys[0]);
        assert_eq!(STANDARD.decode(&keys[0]).expect("base64 key").len(), 16);
        assert!(values(&raw, "Sec-WebSocket-Extensions").is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_c_non_101_is_handshake_failed_without_follow_or_digest_retry() {
        let (addr, requests) = ws_server().await;
        for (path, status) in [("/ws/404", 404), ("/ws/302", 302), ("/ws/401", 401)] {
            let mut req = ws_get(&format!("ws://{addr}{path}"));
            if status == 401 {
                req.auth = WireAuth::Digest {
                    username: "u".into(),
                    password: "pw".into(),
                    algorithm: None,
                    qop: None,
                };
            }
            let before = requests.lock().unwrap().len();
            let err = failed(upgrade(&req, &SendOptions::default()).await);
            assert_eq!(err.code(), "ws.handshake_failed", "{path}");
            assert!(
                matches!(err, HttpError::WsHandshake { status: s } if s == status),
                "{path}: {err:?}"
            );
            assert_eq!(
                requests.lock().unwrap().len(),
                before + 1,
                "{path}: exactly one handshake request"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_c_wrong_accept_is_accept_invalid() {
        let (addr, _) = ws_server().await;
        let req = ws_get(&format!("ws://{addr}/ws/bad-accept"));
        let err = failed(upgrade(&req, &SendOptions::default()).await);
        assert_eq!(err.code(), "ws.accept_invalid");
        assert!(matches!(err, HttpError::WsAccept), "{err:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_c_unoffered_subprotocol_is_subprotocol_invalid() {
        let (addr, _) = ws_server().await;
        let mut req = ws_get(&format!("ws://{addr}/ws/bad-proto"));
        req.headers = headers(&[("Sec-WebSocket-Protocol", "chat.v2")]);
        let err = failed(upgrade(&req, &SendOptions::default()).await);
        assert_eq!(err.code(), "ws.subprotocol_invalid");
        assert!(
            matches!(&err, HttpError::WsSubprotocol { protocol } if protocol == "x.v9"),
            "{err:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_d_frame_sent_with_the_101_head_is_in_leftover() {
        let addr = frame_after_head_server().await;
        let up = upgraded(
            upgrade(
                &ws_get(&format!("ws://{addr}/ws/frame")),
                &SendOptions::default(),
            )
            .await,
        );
        assert_eq!(up.head.status, 101);
        assert_eq!(up.leftover.as_ref(), FRAME);
        let mut ws =
            WebSocketStream::from_partially_read(up.io, up.leftover.to_vec(), Role::Client, None)
                .await;
        let message = tokio::time::timeout(Duration::from_secs(2), ws.next())
            .await
            .expect("frame in time")
            .expect("a message")
            .expect("valid frame");
        assert_eq!(message, Message::Text("hello".into()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_h_timeout_does_not_cut_a_silent_open_socket() {
        let (addr, _) = ws_server().await;
        let mut req = ws_get(&format!("ws://{addr}/ws/late"));
        req.settings.timeout_ms = 500;
        let up = upgraded(upgrade(&req, &SendOptions::default()).await);
        let mut ws =
            WebSocketStream::from_partially_read(up.io, up.leftover.to_vec(), Role::Client, None)
                .await;
        let message = tokio::time::timeout(Duration::from_secs(3), ws.next())
            .await
            .expect("message in time")
            .expect("a message")
            .expect("socket still open after the timeout");
        assert_eq!(message, Message::Text("late".into()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_h_missing_head_is_timeout() {
        let addr = scripted_server(b"", Duration::from_secs(2)).await;
        let mut req = ws_get(&format!("ws://{addr}/ws/chat"));
        req.settings.timeout_ms = 500;
        let start = Instant::now();
        let err = failed(upgrade(&req, &SendOptions::default()).await);
        assert_eq!(err.code(), "http.timeout");
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "took {:?}",
            start.elapsed()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac07_i_cancel_while_waiting_for_head_is_cancelled() {
        let addr = scripted_server(b"", Duration::from_secs(3)).await;
        let req = ws_get(&format!("ws://{addr}/ws/chat"));
        let cancel = CancellationToken::new();
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            trigger.cancel();
        });
        let start = Instant::now();
        let err = failed(connect_upgrade(&req, &SendOptions::default(), cancel).await);
        assert_eq!(err.code(), "http.cancelled");
        assert!(matches!(err, HttpError::Cancelled), "{err:?}");
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "took {:?}",
            start.elapsed()
        );
    }
}
