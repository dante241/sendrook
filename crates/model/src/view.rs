//! Response presentation and send events exchanged with the UI.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cookie::CookieInfo;
use crate::{
    ConsoleScriptLog, Diagnostic, HttpVersion, Id, Redirect, ResponseSource, SentRequest, Size,
    TestResult, Timing, TlsInfo,
};

/// A completed response without its body; the body is read in pages by `snapshot_id`.
/// `sent`/`timing` are `None` for a response loaded from an example.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResponseView {
    pub snapshot_id: Id,
    /// The tab's previous successful response, for diffing.
    pub previous_snapshot_id: Option<Id>,
    /// The history entry this response is, or its send is recorded as (the id is made
    /// when the send starts); `None` when the send is not recorded (history off).
    pub history_id: Option<Id>,
    pub source: ResponseSource,
    pub status: u16,
    pub reason: String,
    pub version: HttpVersion,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub cookies: Vec<CookieInfo>,
    pub size: Size,
    pub timing: Option<Timing>,
    pub redirects: Vec<Redirect>,
    pub tls: Option<TlsInfo>,
    pub sent: Option<SentRequest>,
    pub encoding: Option<String>,
    pub body: BodyInfo,
    pub warnings: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TestResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_logs: Vec<ConsoleScriptLog>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BodyInfo {
    /// Decoded bytes.
    pub len: u64,
    pub mime: Option<String>,
    pub is_text: bool,
    /// Bytes as received, when a content encoding was decoded.
    pub wire_len: Option<u64>,
}

// One event per send state change; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ResponseEvent {
    Started,
    Completed(ResponseView),
    Cancelled,
    Failed(ErrorInfo),
}

/// An engine error as the UI receives it; `detail` holds the message arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ErrorInfo {
    pub code: String,
    pub message: String,
    pub detail: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum TextMode {
    Raw,
    Pretty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TextPage {
    pub start: u64,
    pub lines: Vec<String>,
    pub total_lines: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SearchQuery {
    pub mode: TextMode,
    pub pattern: String,
    pub regex: bool,
    pub case_sensitive: bool,
}

/// Match at `line`, byte range `start..end` within that line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SearchHit {
    pub line: u64,
    pub start: u32,
    pub end: u32,
}

/// A header the transport adds on its own. `value` is `None` when it depends on
/// the connection; `overridden` = a user header with the same name replaces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AutoHeader {
    pub name: String,
    pub value: Option<String>,
    pub disabled: bool,
    pub overridden: bool,
}
