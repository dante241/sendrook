//! Shared helpers for sendrook-http integration tests: raw local TCP servers
//! (127.0.0.1:0 only, AR-101) and `ResolvedRequest` builders.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::time::Duration;

use sendrook_model::{RequestSettings, ResolvedBody, ResolvedRequest};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

/// Plain `200 OK` with an empty body; valid for every method including HEAD.
pub const OK_EMPTY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";

/// A `ResolvedRequest` with no params/headers/body and the default effective settings.
pub fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: Vec::new(),
        headers: Vec::new(),
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
    }
}

/// `(key, value)` pairs from string slices.
pub fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Reads one HTTP/1.1 request: the head up to CRLFCRLF plus a `Content-Length` body.
/// Returns the exact bytes received.
pub async fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).await.expect("read request head");
        if n == 0 {
            return buf;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let content_length = header_lines(&head)
        .into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| {
            value
                .trim()
                .parse::<usize>()
                .expect("numeric content-length")
        })
        .unwrap_or(0);
    while buf.len() < head_end + content_length {
        let n = stream.read(&mut chunk).await.expect("read request body");
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    buf
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Raw capture server: accepts one connection, reads one request, sends its exact
/// bytes through the returned channel, then replies with `response` and closes.
pub async fn capture_server(response: &[u8]) -> (SocketAddr, oneshot::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let raw = read_request(&mut stream).await;
        let _ = tx.send(raw);
        let _ = stream.write_all(&response).await;
        let _ = stream.shutdown().await;
    });
    (addr, rx)
}

/// Scripted responder: serves one connection — reads the request, waits `delay`,
/// writes `response`, then closes the connection (which also terminates a
/// close-delimited body).
pub async fn scripted_server(response: &[u8], delay: Duration) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let _ = read_request(&mut stream).await;
        tokio::time::sleep(delay).await;
        let _ = stream.write_all(&response).await;
        let _ = stream.flush().await;
        let _ = stream.shutdown().await;
    });
    addr
}

/// Splits captured request bytes into the request line and the raw header lines
/// (exact text, no trailing CRLF).
pub fn split_head(raw: &[u8]) -> (String, Vec<String>) {
    let end = find(raw, b"\r\n\r\n").expect("complete request head");
    let head = String::from_utf8(raw[..end].to_vec()).expect("utf-8 head");
    let mut lines = head.split("\r\n").map(str::to_owned);
    let request_line = lines.next().expect("request line");
    (request_line, lines.collect())
}

/// `(name, value)` pairs of a head (request line skipped), value with leading
/// whitespace trimmed, names kept in their exact casing.
pub fn header_lines(head: &str) -> Vec<(String, String)> {
    head.split("\r\n")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .map(|line| {
            let (name, value) = line.split_once(':').expect("header line has ':'");
            (name.to_owned(), value.trim_start().to_owned())
        })
        .collect()
}

/// Header pairs of captured request bytes.
pub fn captured_headers(raw: &[u8]) -> Vec<(String, String)> {
    let end = find(raw, b"\r\n\r\n").expect("complete request head");
    header_lines(&String::from_utf8_lossy(&raw[..end + 2]))
}
