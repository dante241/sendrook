//! Response bodies larger than `spill_bytes` are streamed to disk — identity bodies
//! as they arrive, encoded bodies through the decoder. Local servers only.

mod common;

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
