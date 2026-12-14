//! HTTP/2 via `hyper::client::conn::http2` (used when ALPN negotiates `h2`), and
//! `h2_connect`: a bare HTTP/2 connection for callers that drive it themselves (gRPC).
//! Header names go out lowercase, as h2 requires.

use std::io::Write;
use std::time::Instant;

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::client::conn::http2::SendRequest;
use hyper_util::rt::{TokioExecutor, TokioIo};
use sendrook_model::{EffectiveSettings, HttpVersion, Timing, TlsInfo};
use tokio_util::sync::CancellationToken;
use url::{Position, Url};

use crate::spill::SpillWriter;
use crate::{Alpn, Exchanged, HttpError, Io, SendOptions, bounded, connect, micros};

/// An open HTTP/2 connection; dropping `sender` closes it.
pub struct H2Conn<B> {
    pub sender: SendRequest<B>,
    /// `dns`, `connect` and `tls` only.
    pub timing: Timing,
    pub tls_info: Option<TlsInfo>,
    /// `http://host:port/` (`grpc`, `http`) or `https://host:port/` (`grpcs`, `https`):
    /// the base request URIs on this connection are built from.
    pub origin: Url,
}

/// Opens an HTTP/2 connection: prior knowledge in cleartext for `grpc`/`http`, TLS
/// offering only `h2` for `grpcs`/`https` (no `h2` → `HttpError::H2Required`). An HTTP
/// proxy is always asked for a `CONNECT` tunnel. `settings.timeout_ms` bounds the connect;
/// cancelling drops the connection attempt with `HttpError::Cancelled`.
pub async fn h2_connect<B>(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<H2Conn<B>, HttpError>
where
    B: hyper::body::Body + Send + Unpin + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(HttpError::Cancelled),
        result = bounded(settings.timeout_ms, open(url, settings, opts)) => result,
    }
}

async fn open<B>(
    url: &Url,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<H2Conn<B>, HttpError>
where
    B: hyper::body::Body + Send + Unpin + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let origin = origin(url)?;
    let opened = connect::open(&origin, settings, opts, Alpn::H2).await?;
    if opened.tls_info.is_some() && !opened.h2 {
        return Err(HttpError::H2Required);
    }
    let (sender, conn) =
        hyper::client::conn::http2::handshake(TokioExecutor::new(), TokioIo::new(opened.io))
            .await
            .map_err(|e| HttpError::Protocol(e.to_string()))?;
    tokio::spawn(conn);
    Ok(H2Conn {
        sender,
        timing: Timing {
            dns: micros(opened.dns),
            connect: micros(opened.connect),
            tls: micros(opened.tls),
            ..Timing::default()
        },
        tls_info: opened.tls_info,
        origin,
    })
}

/// `url`'s host and port under `http`/`https`, so default ports (80/443), host parsing
/// and proxy resolution follow the special schemes (`grpc`/`grpcs` are not special).
fn origin(url: &Url) -> Result<Url, HttpError> {
    let invalid = |reason: &str| HttpError::InvalidUrl {
        // Never echo credentials into error messages.
        url: format!(
            "{}{}",
            &url[..Position::BeforeUsername],
            &url[Position::BeforeHost..]
        ),
        reason: reason.to_owned(),
    };
    let scheme = match url.scheme() {
        "grpc" | "http" => "http",
        "grpcs" | "https" => "https",
        other => return Err(invalid(&format!("unsupported scheme {other}"))),
    };
    if url.host_str().is_none_or(str::is_empty) {
        return Err(invalid("no host"));
    }
    let authority = &url[Position::BeforeHost..Position::AfterPort];
    Url::parse(&format!("{scheme}://{authority}/")).map_err(|e| invalid(&e.to_string()))
}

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
