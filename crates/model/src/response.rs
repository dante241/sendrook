use crate::HeaderOrigin;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum HttpVersion {
    #[serde(rename = "HTTP/1.1")]
    Http11,
    #[serde(rename = "HTTP/2")]
    Http2,
}

/// Phase durations in microseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Timing {
    pub dns: u64,
    pub connect: u64,
    pub tls: u64,
    pub ttfb: u64,
    pub download: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Size {
    pub headers: u64,
    /// Body bytes as received.
    pub wire: u64,
    /// Decoded body bytes.
    pub body: u64,
}

/// Decoded response body: in memory up to `spill_bytes`, otherwise streamed to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ResponseBody {
    Memory(Vec<u8>),
    /// A temp file holding the whole body. The caller owns it and must delete it when
    /// done; the transport never removes it.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Redirect {
    pub url: String,
    pub status: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SentRequest {
    pub method: String,
    /// Final URL, with query.
    pub url: String,
    pub version: HttpVersion,
    /// Exactly as written on the wire, in order.
    pub headers: Vec<SentHeader>,
    pub body_size: u64,
}

/// A header as written on the wire, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SentHeader {
    pub name: String,
    pub value: String,
    pub origin: HeaderOrigin,
}

/// Negotiated TLS session of the last hop, captured even when verification is off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TlsInfo {
    pub version: String,
    pub cipher: String,
    pub alpn: Option<String>,
    /// Leaf first, as sent by the peer.
    pub peer_certs: Vec<CertInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CertInfo {
    pub subject: String,
    pub issuer: String,
    /// Unix seconds.
    pub not_before: i64,
    /// Unix seconds.
    pub not_after: i64,
    pub serial_hex: String,
    pub sans: Vec<String>,
    pub sha256_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Response {
    pub status: u16,
    pub reason: String,
    pub version: HttpVersion,
    pub url: String,
    /// Wire order, duplicates kept.
    pub headers: Vec<(String, String)>,
    pub body: ResponseBody,
    pub encoding: Option<String>,
    pub size: Size,
    pub timing: Timing,
    pub redirects: Vec<Redirect>,
    pub tls: Option<TlsInfo>,
    /// Bytes as received when `encoding` is set (the body is then decoded); same
    /// ownership rules as `body`.
    pub wire_body: Option<ResponseBody>,
}
