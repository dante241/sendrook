use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HttpVersion {
    #[serde(rename = "HTTP/1.1")]
    Http11,
    #[serde(rename = "HTTP/2")]
    Http2,
}

/// Phase durations in microseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    pub dns: u64,
    pub connect: u64,
    pub tls: u64,
    pub ttfb: u64,
    pub download: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub headers: u64,
    /// Body bytes as received.
    pub wire: u64,
    /// Decoded body bytes.
    pub body: u64,
}

/// Decoded response body: in memory up to `spill_bytes`, otherwise streamed to disk
/// (AR-44).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseBody {
    Memory(Vec<u8>),
    /// A temp file holding the whole body. The caller owns it and must delete it when
    /// done; the transport never removes it.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redirect {
    pub url: String,
    pub status: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentRequest {
    pub method: String,
    /// Final URL, with query.
    pub url: String,
    pub version: HttpVersion,
    /// Exactly as written on the wire, in order.
    pub headers: Vec<(String, String)>,
    pub body_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}
