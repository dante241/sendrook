use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

/// Transport failure; `code()` is the stable `http.<kind>` identifier.
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("invalid URL {url}: {reason}")]
    InvalidUrl { url: String, reason: String },
    #[error("invalid request: {reason}")]
    InvalidRequest { reason: String },
    #[error("cannot read {}: {source}", path.display())]
    ReadFile { path: PathBuf, source: io::Error },
    #[error("cannot resolve {host}: {message}")]
    Dns { host: String, message: String },
    #[error("cannot connect to {addr}: {source}")]
    Connect { addr: String, source: io::Error },
    #[error("TLS error: {0}")]
    Tls(String),
    #[error("request timed out after {0} ms")]
    Timeout(u64),
    #[error("I/O error: {0}")]
    Io(io::Error),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("more than {0} redirects")]
    TooManyRedirects(u32),
    #[error("proxy error: {0}")]
    Proxy(String),
    #[error("proxy auto-config error: {0}")]
    Pac(String),
    /// The proxy rejected the credentials (407); never carries them.
    #[error("proxy authentication required")]
    ProxyAuth,
    #[error("body error: {0}")]
    Body(String),
    /// Wire auth (Digest, SigV4) failed; the message never carries credentials.
    #[error(transparent)]
    Auth(#[from] sendrook_auth::AuthError),
    /// The server answered a WebSocket handshake with something other than 101.
    #[error("WebSocket handshake failed with status {status}")]
    WsHandshake { status: u16 },
    /// `Sec-WebSocket-Accept` does not match the key sent.
    #[error("invalid Sec-WebSocket-Accept")]
    WsAccept,
    /// The server picked a subprotocol the request did not offer.
    #[error("server chose subprotocol {protocol} that was not offered")]
    WsSubprotocol { protocol: String },
    #[error("cancelled")]
    Cancelled,
    /// An `h2_connect` server that did not agree to HTTP/2 over TLS.
    #[error("the server does not speak HTTP/2")]
    H2Required,
}

impl HttpError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidUrl { .. } => "http.invalid_url",
            Self::InvalidRequest { .. } => "http.invalid_request",
            Self::ReadFile { .. } => "http.read_file",
            Self::Dns { .. } => "http.dns",
            Self::Connect { .. } => "http.connect",
            Self::Tls(_) => "http.tls",
            Self::Timeout(_) => "http.timeout",
            Self::Io(_) => "http.io",
            Self::Protocol(_) => "http.protocol",
            Self::TooManyRedirects(_) => "http.too_many_redirects",
            Self::Proxy(_) => "http.proxy",
            Self::Pac(_) => "http.pac",
            Self::ProxyAuth => "http.proxy_auth",
            Self::Body(_) => "http.body",
            Self::Auth(e) => e.code(),
            Self::WsHandshake { .. } => "ws.handshake_failed",
            Self::WsAccept => "ws.accept_invalid",
            Self::WsSubprotocol { .. } => "ws.subprotocol_invalid",
            Self::Cancelled => "http.cancelled",
            Self::H2Required => "grpc.h2_required",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::InvalidUrl { url, reason } => {
                vec![("url", url.clone()), ("reason", reason.clone())]
            }
            Self::InvalidRequest { reason } => vec![("reason", reason.clone())],
            Self::ReadFile { path, source } => vec![
                ("path", path.display().to_string()),
                ("message", source.to_string()),
            ],
            Self::Dns { host, message } => {
                vec![("host", host.clone()), ("message", message.clone())]
            }
            Self::Connect { addr, source } => {
                vec![("addr", addr.clone()), ("message", source.to_string())]
            }
            Self::Tls(message)
            | Self::Protocol(message)
            | Self::Proxy(message)
            | Self::Pac(message)
            | Self::Body(message) => vec![("message", message.clone())],
            Self::Timeout(ms) => vec![("ms", ms.to_string())],
            Self::Io(e) => vec![("message", e.to_string())],
            Self::Auth(e) => e.args(),
            Self::TooManyRedirects(max) => vec![("max", max.to_string())],
            Self::WsHandshake { status } => vec![("status", status.to_string())],
            Self::WsSubprotocol { protocol } => vec![("protocol", protocol.clone())],
            Self::ProxyAuth | Self::WsAccept | Self::Cancelled | Self::H2Required => Vec::new(),
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}

impl From<io::Error> for HttpError {
    /// TLS failures (e.g. a client-certificate alert after a TLS 1.3 handshake) reach us
    /// as I/O errors wrapping a `rustls::Error`; report them as TLS errors.
    fn from(e: io::Error) -> Self {
        match e
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        {
            Some(tls) => Self::Tls(tls.to_string()),
            None => Self::Io(e),
        }
    }
}
