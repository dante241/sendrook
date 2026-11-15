use std::io;

/// Transport failure; `code()` is the stable `http.<kind>` identifier (D7).
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("cannot resolve {host}: {message}")]
    Dns { host: String, message: String },
    #[error("cannot connect to {addr}: {source}")]
    Connect { addr: String, source: io::Error },
    #[error("TLS handshake failed: {0}")]
    Tls(String),
    #[error("request timed out after {0} ms")]
    Timeout(u64),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("cannot encode request body: {0}")]
    Body(String),
}

impl HttpError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Dns { .. } => "http.dns",
            Self::Connect { .. } => "http.connect",
            Self::Tls(_) => "http.tls",
            Self::Timeout(_) => "http.timeout",
            Self::Io(_) => "http.io",
            Self::Protocol(_) => "http.protocol",
            Self::Body(_) => "http.body",
        }
    }
}
