//! HTTP/2 via `hyper::client::conn::http2` (used when ALPN negotiates `h2`).
//! Header names go out lowercase, as h2 requires.

use std::io::Write;
use std::time::Instant;

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper_util::rt::{TokioExecutor, TokioIo};
use sendrook_model::HttpVersion;
use url::Url;

use crate::spill::SpillWriter;
use crate::{Exchanged, HttpError, Io};

pub(crate) async fn exchange(
    io: Box<dyn Io>,
    method: &str,
    url: &Url,
    headers: Vec<(String, String)>,
    body: Option<&[u8]>,
    spill_bytes: u64,
) -> Result<Exchanged, HttpError> {
    let protocol = |e: &dyn std::fmt::Display| HttpError::Protocol(e.to_string());
    let (mut sender, conn) = hyper::client::conn::http2::handshake::<_, _, Full<Bytes>>(
        TokioExecutor::new(),
        TokioIo::new(io),
    )
    .await
    .map_err(|e| protocol(&e))?;
    tokio::spawn(conn);

    let sent_headers: Vec<(String, String)> = headers
        .into_iter()
        .map(|(n, v)| (n.to_ascii_lowercase(), v))
        .collect();
    let mut request = http::Request::builder()
        .method(method.as_bytes())
        .uri(url.as_str());
    for (name, value) in &sent_headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let body_size = body.map_or(0, <[u8]>::len) as u64;
    let request = request
        .body(Full::new(Bytes::copy_from_slice(body.unwrap_or_default())))
        .map_err(|e| protocol(&e))?;

    let started = Instant::now();
    let response = sender
        .send_request(request)
        .await
        .map_err(|e| protocol(&e))?;
    let first_byte = Instant::now();
    let (parts, mut incoming) = response.into_parts();
    let mut body = SpillWriter::new(spill_bytes);
    while let Some(frame) = incoming.frame().await {
        if let Ok(data) = frame.map_err(|e| protocol(&e))?.into_data() {
            body.write_all(&data)?;
        }
    }

    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let header_bytes = headers
        .iter()
        .map(|(n, v)| (n.len() + v.len()) as u64)
        .sum();
    Ok(Exchanged {
        version: HttpVersion::Http2,
        status: parts.status.as_u16(),
        reason: parts
            .status
            .canonical_reason()
            .unwrap_or_default()
            .to_owned(),
        headers,
        header_bytes,
        body,
        sent_headers,
        body_size,
        ttfb: first_byte.duration_since(started),
        download: first_byte.elapsed(),
    })
}
