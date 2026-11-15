//! Sendrook HTTP transport with exact wire control and timing.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod body;
mod connect;
mod error;
mod h1;
mod h2;
mod tls;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use sendrook_model::{HttpVersion, ResolvedRequest, Response, SentRequest, Size, Timing};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;
use url::Url;

pub use error::HttpError;

/// Transport options that are not part of the request itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendOptions {
    /// `None` = system resolver; `Some` = only these name servers (`Some(vec![])` = none).
    pub dns_servers: Option<Vec<SocketAddr>>,
}

// Returned once per request; boxing would only complicate the contract's pattern matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Completed {
        response: Response,
        sent: SentRequest,
    },
    Cancelled,
}

/// Sends one request. Cancellation yields `Outcome::Cancelled`, not an error;
/// `settings.timeout_ms` bounds the whole exchange (0 = no limit).
pub async fn send(
    req: &ResolvedRequest,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<Outcome, HttpError> {
    let timeout_ms = req.settings.timeout_ms;
    let bounded = async {
        let exchange = exchange(req, opts);
        if timeout_ms == 0 {
            return exchange.await;
        }
        tokio::time::timeout(Duration::from_millis(timeout_ms), exchange)
            .await
            .map_err(|_| HttpError::Timeout(timeout_ms))?
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Ok(Outcome::Cancelled),
        result = bounded => result.map(|(response, sent)| Outcome::Completed { response, sent }),
    }
}

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// What a protocol codec (h1/h2) reports back for one exchange.
pub(crate) struct Exchanged {
    pub version: HttpVersion,
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub header_bytes: u64,
    pub body: Vec<u8>,
    pub sent_headers: Vec<(String, String)>,
    pub body_size: u64,
    pub ttfb: Duration,
    pub download: Duration,
}

async fn exchange(
    req: &ResolvedRequest,
    opts: &SendOptions,
) -> Result<(Response, SentRequest), HttpError> {
    let started = Instant::now();
    let url = request_url(req)?;
    let host = url
        .host()
        .ok_or_else(|| HttpError::Protocol(format!("URL has no host: {url}")))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| HttpError::Protocol(format!("URL has no port: {url}")))?;
    let body = body::encode(&req.body).await?;

    let conn = connect::tcp(host.clone(), port, opts).await?;
    let tls_started = Instant::now();
    let (io, h2, tls): (Box<dyn Io>, bool, Duration) = if url.scheme() == "https" {
        let (stream, h2) = tls::handshake(conn.stream, host).await?;
        (Box::new(stream), h2, tls_started.elapsed())
    } else {
        (Box::new(conn.stream), false, Duration::ZERO)
    };

    let ex = if h2 {
        let headers = request_headers(req, None, body.as_ref());
        h2::exchange(io, &req.method, &url, headers, body.map(|b| b.bytes)).await?
    } else {
        let headers = request_headers(req, Some(host_header(&url)), body.as_ref());
        h1::exchange(io, &req.method, &url, headers, body.map(|b| b.bytes)).await?
    };

    let micros = |d: Duration| u64::try_from(d.as_micros()).unwrap_or(u64::MAX);
    let wire = ex.body.len() as u64;
    let decoded = body::decode(&ex.headers, ex.body, req.settings.spill_bytes)?;
    let size = Size {
        headers: ex.header_bytes,
        wire,
        body: decoded.size,
    };
    let response = Response {
        status: ex.status,
        reason: ex.reason,
        version: ex.version,
        url: url.to_string(),
        headers: ex.headers,
        body: decoded.body,
        encoding: decoded.encoding,
        size,
        timing: Timing {
            dns: micros(conn.dns),
            connect: micros(conn.connect),
            tls: micros(tls),
            ttfb: micros(ex.ttfb),
            download: micros(ex.download),
            total: micros(started.elapsed()),
        },
        redirects: Vec::new(),
    };
    let sent = SentRequest {
        method: req.method.clone(),
        url: url.to_string(),
        version: ex.version,
        headers: ex.sent_headers,
        body_size: ex.body_size,
    };
    Ok((response, sent))
}

/// `req.url` with `req.params` appended (RFC 3986 percent-encoding) and no fragment.
fn request_url(req: &ResolvedRequest) -> Result<Url, HttpError> {
    let mut url =
        Url::parse(&req.url).map_err(|e| HttpError::Protocol(format!("invalid URL: {e}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(HttpError::Protocol(format!(
            "unsupported scheme: {}",
            url.scheme()
        )));
    }
    url.set_fragment(None);
    if !req.params.is_empty() {
        let mut query = url.query().unwrap_or_default().to_owned();
        for (key, value) in &req.params {
            if !query.is_empty() {
                query.push('&');
            }
            percent_encode(key, &mut query);
            query.push('=');
            percent_encode(value, &mut query);
        }
        url.set_query(Some(&query));
    }
    Ok(url)
}

fn percent_encode(s: &str, out: &mut String) {
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
}

fn host_header(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// Headers to send, in order: auto headers first (each dropped when disabled or when the
/// user sets the same name), then the user's headers exactly as entered (AR-42).
fn request_headers(
    req: &ResolvedRequest,
    host: Option<String>,
    body: Option<&body::Encoded>,
) -> Vec<(String, String)> {
    let content_length = match body {
        Some(body) => Some(body.bytes.len().to_string()),
        // Methods that normally carry a body announce an empty one (RFC 9110 §8.6).
        None => ["POST", "PUT", "PATCH"]
            .iter()
            .any(|m| req.method.eq_ignore_ascii_case(m))
            .then(|| "0".to_owned()),
    };
    let auto = [
        ("Host", host),
        (
            "User-Agent",
            Some(concat!("sendrook/", env!("CARGO_PKG_VERSION")).to_owned()),
        ),
        ("Accept", Some("*/*".to_owned())),
        ("Accept-Encoding", Some("gzip, deflate, br".to_owned())),
        ("Content-Length", content_length),
        ("Content-Type", body.and_then(|b| b.content_type.clone())),
    ];
    auto.into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .filter(|(name, _)| {
            let disabled = req
                .disabled_auto_headers
                .iter()
                .any(|d| d.eq_ignore_ascii_case(name));
            let overridden = req
                .headers
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case(name));
            !disabled && !overridden
        })
        .map(|(name, value)| (name.to_owned(), value))
        .chain(req.headers.iter().cloned())
        .collect()
}
