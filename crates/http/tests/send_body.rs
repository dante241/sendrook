//! Request body encoding + Content-Type, response decompression + spill.
//! Local servers only.

use crate::common;

use std::io::Write;
use std::time::Duration;

use common::{OK_EMPTY, capture_server, pairs, resolved, scripted_server, split_head};
use sendrook_http::{Outcome, SendOptions, send};
use sendrook_model::{
    RawLang, ResolvedBody, ResolvedPart, ResolvedPartValue, ResolvedRequest, Response, ResponseBody,
};
use tokio_util::sync::CancellationToken;

async fn completed(req: &ResolvedRequest) -> Response {
    match send(req, &SendOptions::default(), CancellationToken::new()).await {
        Ok(Outcome::Completed { response, .. }) => response,
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

/// Sends `method` with `body` (and extra user headers) to a capture server;
/// returns the raw header lines and the body bytes the server received.
async fn capture_body(
    method: &str,
    body: ResolvedBody,
    headers: &[(&str, &str)],
) -> (Vec<String>, Vec<u8>) {
    let (addr, rx) = capture_server(OK_EMPTY).await;
    let mut req = resolved(method, &format!("http://{addr}/upload"));
    req.body = body;
    req.headers = common::headers(headers);
    completed(&req).await;
    let raw = rx.await.expect("captured request");
    let (_, lines) = split_head(&raw);
    let start = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("head end")
        + 4;
    (lines, raw[start..].to_vec())
}

/// Values of every header line named `name` (case-insensitive).
fn values<'a>(lines: &'a [String], name: &str) -> Vec<&'a str> {
    lines
        .iter()
        .filter_map(|l| l.split_once(':'))
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
        .collect()
}

fn raw(lang: RawLang, text: &str) -> ResolvedBody {
    ResolvedBody::Raw {
        lang,
        text: text.into(),
    }
}

// ---------------------------------------------------------------- request bodies

#[tokio::test(flavor = "multi_thread")]
async fn ac13_raw_bodies_get_content_type_by_language() {
    for (lang, text, content_type) in [
        (RawLang::Json, r#"{"a":1}"#, "application/json"),
        (RawLang::Xml, "<a>1</a>", "application/xml"),
        (RawLang::Text, "plain words", "text/plain"),
    ] {
        let (lines, body) = capture_body("POST", raw(lang, text), &[]).await;
        assert_eq!(values(&lines, "content-type"), [content_type], "{lang:?}");
        assert_eq!(body, text.as_bytes(), "{lang:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_user_content_type_wins_and_is_the_only_line() {
    let (lines, _) = capture_body(
        "POST",
        raw(RawLang::Json, "{}"),
        &[("Content-Type", "application/vnd.api+json")],
    )
    .await;
    assert_eq!(values(&lines, "content-type"), ["application/vnd.api+json"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_form_urlencoded_body() {
    let (lines, body) = capture_body(
        "POST",
        ResolvedBody::FormUrlencoded(pairs(&[("a", "1"), ("b", "x y")])),
        &[],
    )
    .await;
    assert_eq!(
        values(&lines, "content-type"),
        ["application/x-www-form-urlencoded"]
    );
    // Space is `%20` so the body equals the cURL export payload (M4 AC-08.b).
    assert_eq!(String::from_utf8(body).unwrap(), "a=1&b=x%20y");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_multipart_text_and_file_parts() {
    let dir = tempfile::tempdir().unwrap();
    // The file read is not named like the part: name and type come from `file_name`.
    let png = dir.path().join("sha256-abc");
    let png_bytes: Vec<u8> = (0..=255u8).cycle().take(1500).collect();
    std::fs::write(&png, &png_bytes).unwrap();

    let (lines, body) = capture_body(
        "POST",
        ResolvedBody::Multipart(vec![
            ResolvedPart {
                name: "field".into(),
                value: ResolvedPartValue::Text("hello".into()),
            },
            ResolvedPart {
                name: "upload".into(),
                value: ResolvedPartValue::File {
                    path: png.clone(),
                    file_name: "pic.png".into(),
                    content_type: None,
                },
            },
        ]),
        &[],
    )
    .await;

    let content_type = values(&lines, "content-type");
    assert_eq!(content_type.len(), 1, "lines: {lines:?}");
    assert!(
        content_type[0].starts_with("multipart/form-data"),
        "{content_type:?}"
    );
    let boundary = multer::parse_boundary(content_type[0]).expect("boundary");
    let stream = tokio_util::io::ReaderStream::new(std::io::Cursor::new(body));
    let mut multipart = multer::Multipart::new(stream, boundary);

    let text = multipart.next_field().await.unwrap().expect("text part");
    assert_eq!(text.name(), Some("field"));
    assert_eq!(text.file_name(), None);
    assert_eq!(text.bytes().await.unwrap().as_ref(), b"hello");

    let file = multipart.next_field().await.unwrap().expect("file part");
    assert_eq!(file.name(), Some("upload"));
    assert_eq!(file.file_name(), Some("pic.png"));
    assert_eq!(
        file.content_type().map(|m| m.essence_str().to_owned()),
        Some("image/png".to_owned())
    );
    assert_eq!(file.bytes().await.unwrap().as_ref(), png_bytes.as_slice());

    assert!(
        multipart.next_field().await.unwrap().is_none(),
        "exactly 2 parts"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_binary_body_is_file_content_with_its_length() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("payload.bin");
    let content: Vec<u8> = (0..3000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&path, &content).unwrap();

    let (lines, body) = capture_body("PUT", ResolvedBody::Binary(path), &[]).await;
    assert_eq!(values(&lines, "content-length"), ["3000"]);
    assert_eq!(body, content);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_post_without_body_sends_zero_content_length() {
    let (lines, body) = capture_body("POST", ResolvedBody::None, &[]).await;
    assert_eq!(values(&lines, "content-length"), ["0"]);
    assert!(body.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_get_without_body_sends_no_content_length() {
    let (lines, _) = capture_body("GET", ResolvedBody::None, &[]).await;
    assert!(
        values(&lines, "content-length").is_empty(),
        "lines: {lines:?}"
    );
}

// ---------------------------------------------------------------- response decoding + spill

const OK_JSON: &[u8] = br#"{"ok":true}"#;

fn compress(encoding: &str, data: &[u8]) -> Vec<u8> {
    match encoding {
        "gzip" => {
            let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(data).unwrap();
            enc.finish().unwrap()
        }
        // HTTP "deflate" is the zlib format (RFC 9110 §8.4.1.2).
        "deflate" => {
            let mut enc =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(data).unwrap();
            enc.finish().unwrap()
        }
        "br" => {
            let mut enc = brotli::CompressorWriter::new(Vec::new(), 4096, 5, 22);
            enc.write_all(data).unwrap();
            enc.into_inner()
        }
        other => panic!("unknown encoding {other}"),
    }
}

fn response_with_body(extra_header: &str, body: &[u8]) -> Vec<u8> {
    let mut raw = format!(
        "HTTP/1.1 200 OK\r\n{extra_header}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    raw
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_compressed_responses_are_decoded() {
    for encoding in ["gzip", "br", "deflate"] {
        let compressed = compress(encoding, OK_JSON);
        let addr = scripted_server(
            &response_with_body(&format!("Content-Encoding: {encoding}\r\n"), &compressed),
            Duration::ZERO,
        )
        .await;
        let response = completed(&resolved("GET", &format!("http://{addr}/"))).await;
        assert_eq!(
            response.body,
            ResponseBody::Memory(OK_JSON.to_vec()),
            "{encoding}"
        );
        assert_eq!(response.encoding.as_deref(), Some(encoding));
        assert_eq!(response.size.wire, compressed.len() as u64, "{encoding}");
        assert_eq!(response.size.body, OK_JSON.len() as u64, "{encoding}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_body_over_spill_limit_goes_to_a_file() {
    let content: Vec<u8> = (0..4096u32).map(|i| (i % 97) as u8).collect();
    let addr = scripted_server(&response_with_body("", &content), Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = 1024;
    let response = completed(&req).await;
    match &response.body {
        ResponseBody::File(path) => {
            assert_eq!(std::fs::read(path).unwrap(), content);
            let _ = std::fs::remove_file(path);
        }
        ResponseBody::Memory(bytes) => {
            panic!("expected spill, got {} bytes in memory", bytes.len())
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_body_under_spill_limit_stays_in_memory() {
    let content = vec![b'm'; 512];
    let addr = scripted_server(&response_with_body("", &content), Duration::ZERO).await;
    let mut req = resolved("GET", &format!("http://{addr}/"));
    req.settings.spill_bytes = 1024;
    let response = completed(&req).await;
    assert_eq!(response.body, ResponseBody::Memory(content));
}
