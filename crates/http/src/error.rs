use std::io;
use std::path::PathBuf;

/// Transport failure; `code()` is the stable `http.<kind>` identifier (D7).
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
    #[error("body error: {0}")]
    Body(String),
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
            Self::Body(_) => "http.body",
        }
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
