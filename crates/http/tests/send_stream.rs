//! Response bodies larger than `spill_bytes` are streamed to disk — identity bodies
//! as they arrive, encoded bodies through the decoder. Local servers only.

use crate::common;

use std::io::Write;
use std::time::Duration;

use common::{resolved, scripted_server};
use sendrook_http::{Outcome, SendOptions, send};
use sendrook_model::{ResolvedRequest, Response, ResponseBody};
use tokio_util::sync::CancellationToken;

const SPILL: u64 = 64 * 1024;
const BIG: usize = 2 * 1024 * 1024;

async fn completed(req: &ResolvedRequest) -> Response {
    match send(req, &SendOptions::default(), CancellationToken::new()).await {
        Ok(Outcome::Completed { response, .. }) => response,
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

/// Pseudo-random bytes so compression and framing bugs show up as content mismatches.
fn payload(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x9E37_79B9;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

/// Asserts the body was spilled with exactly `expected`, then removes the body file and
/// any spilled wire file (the caller owns both).
fn assert_spilled(response: &Response, expected: &[u8]) {
    if let Some(ResponseBody::File(wire)) = &response.wire_body {
        std::fs::remove_file(wire).unwrap();
    }
    match &response.body {
        ResponseBody::File(path) => {
            let content = std::fs::read(path).unwrap();
            std::fs::remove_file(path).unwrap();
            assert!(content == expected, "spilled content differs");
        }
        ResponseBody::Memory(bytes) => {
            panic!("expected a spill, got {} bytes in memory", bytes.len())
        }
    }
}

async fn fetch(raw: &[u8]) -> Response {
    let addr = scripted_server(raw, Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = SPILL;
    completed(&req).await
}

fn with_head(head: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = head.as_bytes().to_vec();
    raw.extend_from_slice(body);
    raw
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_content_length_body_streams_to_file() {
    let body = payload(BIG);
    let raw = with_head(
        &format!("HTTP/1.1 200 OK\r\nContent-Length: {BIG}\r\n\r\n"),
        &body,
    );
    let response = fetch(&raw).await;
    assert_eq!(response.size.wire, BIG as u64);
    assert_eq!(response.size.body, BIG as u64);
    assert_eq!(response.encoding, None);
    assert_spilled(&response, &body);
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_chunked_body_streams_to_file() {
    let body = payload(BIG);
    let mut chunked = Vec::new();
    for chunk in body.chunks(100_000) {
        chunked.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        chunked.extend_from_slice(chunk);
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    let raw = with_head(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
        &chunked,
    );
    let response = fetch(&raw).await;
    assert_eq!(response.size.body, BIG as u64);
    assert_spilled(&response, &body);
}

#[tokio::test(flavor = "multi_thread")]
async fn identity_close_delimited_body_streams_to_file() {
    let body = payload(BIG);
    let raw = with_head("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n", &body);
    let response = fetch(&raw).await;
    assert_eq!(response.size.body, BIG as u64);
    assert_spilled(&response, &body);
}

#[tokio::test(flavor = "multi_thread")]
async fn gzip_body_decodes_to_file() {
    // Highly compressible: the wire body stays under the limit, the decoded one does not.
    let body: Vec<u8> = b"sendrook streams large bodies to disk\n"
        .iter()
        .copied()
        .cycle()
        .take(BIG)
        .collect();
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&body).unwrap();
    let compressed = enc.finish().unwrap();
    assert!(
        (compressed.len() as u64) < SPILL,
        "test setup: wire must stay small"
    );

    let raw = with_head(
        &format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            compressed.len()
        ),
        &compressed,
    );
    let response = fetch(&raw).await;
    assert_eq!(response.encoding.as_deref(), Some("gzip"));
    assert_eq!(response.size.wire, compressed.len() as u64);
    assert_eq!(response.size.body, BIG as u64);
    assert_spilled(&response, &body);
}

#[tokio::test(flavor = "multi_thread")]
async fn gzip_body_larger_than_limit_on_the_wire_decodes_to_file() {
    // Incompressible: both the wire body and the decoded body exceed the limit.
    let body = payload(BIG);
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(&body).unwrap();
    let compressed = enc.finish().unwrap();
    assert!(
        (compressed.len() as u64) > SPILL,
        "test setup: wire must spill"
    );

    let raw = with_head(
        &format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            compressed.len()
        ),
        &compressed,
    );
    let response = fetch(&raw).await;
    assert_eq!(response.size.wire, compressed.len() as u64);
    assert_eq!(response.size.body, BIG as u64);
    assert_spilled(&response, &body);
}

mod sse_stream {
    //! `send_streaming`: head first, body bytes in order through `chunks` until the server
    //! closes, the redirect/cookie loop of `send`, SSE auto headers, cancel and timeout.

    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use sendrook_http::{CookieJar, HttpError, SendOptions, Streamed, send_streaming};
    use sendrook_model::ResolvedRequest;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::Notify;
    use tokio_util::sync::CancellationToken;
    use url::Url;

    use crate::common::{captured_headers, headers, read_request, resolved, split_head};

    /// Close-delimited event-stream head.
    const HEAD: &[u8] =
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
    /// What `/sse/bytes` writes after `HEAD`, one write each.
    const PARTS: [&str; 3] = ["data: a\n\n", "id: 7\ndata: bb\n\n", ": c\n\n"];

    #[derive(Default)]
    struct Log {
        /// Request bytes, one entry per connection, in arrival order.
        requests: Mutex<Vec<Vec<u8>>>,
        /// Set when `/sse/prices` has finished its 300 ms wait.
        waited: AtomicBool,
        /// Notified when the client closed a `/sse/hold` connection.
        closed: Notify,
    }

    fn chunk(data: &str) -> Vec<u8> {
        format!("{:x}\r\n{data}\r\n", data.len()).into_bytes()
    }

    async fn serve(path: &str, mut s: TcpStream, log: &Log) {
        match path {
            "/sse/prices" => {
                let _ = s
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                          Transfer-Encoding: chunked\r\n\r\n",
                    )
                    .await;
                let _ = s.write_all(&chunk("event: price\ndata: 1\n\n")).await;
                let _ = s.flush().await;
                tokio::time::sleep(Duration::from_millis(300)).await;
                log.waited.store(true, Ordering::SeqCst);
                let _ = s.write_all(&chunk("event: price\ndata: 2\n\n")).await;
                let _ = s.write_all(b"0\r\n\r\n").await;
            }
            "/sse/start" => {
                let _ = s
                    .write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /sse/prices\r\n\
                          Set-Cookie: hop=1; Path=/\r\nContent-Length: 0\r\n\r\n",
                    )
                    .await;
            }
            "/sse/bytes" => {
                let _ = s.write_all(HEAD).await;
                for part in PARTS {
                    let _ = s.write_all(part.as_bytes()).await;
                    let _ = s.flush().await;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            "/sse/hold" => {
                let _ = s.write_all(HEAD).await;
                let _ = s.write_all(b"data: 1\n\n").await;
                let _ = s.flush().await;
                let mut sink = [0u8; 256];
                while matches!(s.read(&mut sink).await, Ok(n) if n > 0) {}
                log.closed.notify_one();
                return;
            }
            "/sse/quiet" => {
                let _ = s.write_all(HEAD).await;
                let _ = s.flush().await;
                tokio::time::sleep(Duration::from_secs(1)).await;
                let _ = s.write_all(b"data: late\n\n").await;
            }
            "/sse/slow-head" => tokio::time::sleep(Duration::from_secs(2)).await,
            _ => {
                let _ = s.write_all(HEAD).await;
                let _ = s.write_all(b"data: x\n\n").await;
            }
        }
        let _ = s.flush().await;
        let _ = s.shutdown().await;
    }

    /// Serves any number of connections, one request each, answering by path (`serve`).
    async fn sse_server() -> (SocketAddr, Arc<Log>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let log = Arc::new(Log::default());
        let seen = log.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let seen = seen.clone();
                tokio::spawn(async move {
                    let raw = read_request(&mut stream).await;
                    let (request_line, _) = split_head(&raw);
                    let path = request_line.split(' ').nth(1).unwrap_or("/").to_owned();
                    seen.requests.lock().unwrap().push(raw);
                    serve(&path, stream, &seen).await;
                });
            }
        });
        (addr, log)
    }

    async fn open(req: &ResolvedRequest, opts: &SendOptions) -> Streamed {
        match send_streaming(req, opts, CancellationToken::new()).await {
            Ok(streamed) => streamed,
            Err(e) => panic!("unexpected error {}: {e}", e.code()),
        }
    }

    /// Every remaining byte of the stream, until the channel yields `None`.
    async fn rest(streamed: &mut Streamed) -> Vec<u8> {
        let mut out = Vec::new();
        while let Some(item) = tokio::time::timeout(Duration::from_secs(5), streamed.chunks.recv())
            .await
            .expect("stream ended in time")
        {
            match item {
                Ok(bytes) => out.extend_from_slice(&bytes),
                Err(e) => panic!("stream error {}: {e}", e.code()),
            }
        }
        out
    }

    /// Reads chunks until the received bytes contain `needle`.
    async fn until(streamed: &mut Streamed, needle: &str) -> Vec<u8> {
        let mut out = Vec::new();
        while !String::from_utf8_lossy(&out).contains(needle) {
            match tokio::time::timeout(Duration::from_secs(5), streamed.chunks.recv())
                .await
                .expect("chunk in time")
            {
                Some(Ok(bytes)) => out.extend_from_slice(&bytes),
                Some(Err(e)) => panic!("stream error {}: {e}", e.code()),
                None => panic!("stream ended before {needle:?}"),
            }
        }
        out
    }

    fn values(raw: &[u8], name: &str) -> Vec<String> {
        captured_headers(raw)
            .into_iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_a_head_and_first_event_arrive_before_the_server_finishes() {
        let (addr, log) = sse_server().await;
        let req = resolved("GET", &format!("http://{addr}/sse/prices"));
        let mut streamed = open(&req, &SendOptions::default()).await;
        assert_eq!(streamed.head.status, 200);
        assert!(
            streamed.head.headers.iter().any(|(n, v)| {
                n.eq_ignore_ascii_case("content-type") && v == "text/event-stream"
            }),
            "head {:?}",
            streamed.head.headers
        );
        until(&mut streamed, "event: price").await;
        assert!(
            !log.waited.load(Ordering::SeqCst),
            "first event only arrived after the server's 300 ms wait"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_b_chunks_are_the_server_bytes_in_order_then_none() {
        let (addr, _) = sse_server().await;
        let req = resolved("GET", &format!("http://{addr}/sse/bytes"));
        let mut streamed = open(&req, &SendOptions::default()).await;
        assert_eq!(rest(&mut streamed).await, PARTS.concat().as_bytes());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_c_auto_accept_and_identity_encoding_user_value_wins() {
        let (addr, log) = sse_server().await;
        let req = resolved("GET", &format!("http://{addr}/sse/gzip"));
        rest(&mut open(&req, &SendOptions::default()).await).await;
        let mut user = req.clone();
        user.headers = headers(&[("Accept-Encoding", "gzip")]);
        rest(&mut open(&user, &SendOptions::default()).await).await;

        let requests = log.requests.lock().unwrap();
        assert_eq!(values(&requests[0], "Accept"), ["text/event-stream"]);
        assert_eq!(values(&requests[0], "Accept-Encoding"), ["identity"]);
        assert_eq!(values(&requests[1], "Accept-Encoding"), ["gzip"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_d_redirect_is_followed_and_its_cookie_stored() {
        let (addr, log) = sse_server().await;
        let jar = Arc::new(CookieJar::new());
        let opts = SendOptions {
            cookies: Some(jar.clone()),
            ..SendOptions::default()
        };
        let req = resolved("GET", &format!("http://{addr}/sse/start"));
        let mut streamed = open(&req, &opts).await;
        assert_eq!(streamed.head.status, 200);
        let body = rest(&mut streamed).await;
        assert!(String::from_utf8_lossy(&body).contains("event: price"));

        let requests = log.requests.lock().unwrap();
        assert_eq!(requests.len(), 2, "hops");
        let (request_line, _) = split_head(&requests[1]);
        assert_eq!(request_line, "GET /sse/prices HTTP/1.1");
        assert_eq!(values(&requests[1], "Cookie"), ["hop=1"]);
        let stored = jar.header_value(&Url::parse(&format!("http://{addr}/")).unwrap());
        assert_eq!(stored.as_deref(), Some("hop=1"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_e_cancel_mid_stream_closes_channel_and_socket() {
        let (addr, log) = sse_server().await;
        let req = resolved("GET", &format!("http://{addr}/sse/hold"));
        let cancel = CancellationToken::new();
        let mut streamed = match send_streaming(&req, &SendOptions::default(), cancel.clone()).await
        {
            Ok(streamed) => streamed,
            Err(e) => panic!("unexpected error {}: {e}", e.code()),
        };
        until(&mut streamed, "data: 1").await;
        cancel.cancel();
        tokio::time::timeout(Duration::from_secs(1), async {
            while streamed.chunks.recv().await.is_some() {}
        })
        .await
        .expect("channel closed within 1 s");
        tokio::time::timeout(Duration::from_secs(1), log.closed.notified())
            .await
            .expect("server saw the TCP close within 1 s");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac08_f_timeout_bounds_the_head_not_the_stream() {
        let (addr, _) = sse_server().await;
        let mut req = resolved("GET", &format!("http://{addr}/sse/quiet"));
        req.settings.timeout_ms = 500;
        let body = rest(&mut open(&req, &SendOptions::default()).await).await;
        assert!(
            String::from_utf8_lossy(&body).contains("data: late"),
            "body {:?}",
            String::from_utf8_lossy(&body)
        );

        req.url = format!("http://{addr}/sse/slow-head");
        let start = Instant::now();
        let result = send_streaming(&req, &SendOptions::default(), CancellationToken::new()).await;
        let err: HttpError = match result {
            Ok(streamed) => panic!("expected http.timeout, got status {}", streamed.head.status),
            Err(e) => e,
        };
        assert_eq!(err.code(), "http.timeout");
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "took {:?}",
            start.elapsed()
        );
    }
}
