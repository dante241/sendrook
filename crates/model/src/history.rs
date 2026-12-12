//! Request history: limits from user settings, stored entries and their queries, and the
//! data folder move.

use serde::{Deserialize, Serialize};

use crate::{
    ConsoleScriptLog, Diagnostic, Extra, HttpVersion, Id, Request, RequestDraft, ResponseView,
    SentRequest, Size, TestResult, Timing,
};

/// How much history is kept, over every workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct HistorySettings {
    /// Older entries are removed.
    pub max_days: u32,
    /// Oldest entries are removed beyond this count.
    pub max_entries: u32,
    /// Longer response bodies are cut and marked truncated.
    pub max_body_bytes: u64,
    /// Responses kept per request.
    pub per_request: u32,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            max_days: 30,
            max_entries: 5000,
            max_body_bytes: 1_048_576,
            per_request: 10,
            extra: Extra::new(),
        }
    }
}

impl HistorySettings {
    /// Checks every limit against its range; reports the first one out of range.
    pub fn validate(&self) -> Result<(), HistoryLimitError> {
        let checks = [
            ("max_days", u64::from(self.max_days), 1, 365),
            ("max_entries", u64::from(self.max_entries), 1, 50_000),
            ("max_body_bytes", self.max_body_bytes, 1024, 10_485_760),
            ("per_request", u64::from(self.per_request), 2, 50),
        ];
        match checks
            .into_iter()
            .find(|&(_, value, min, max)| !(min..=max).contains(&value))
        {
            Some((field, _, min, max)) => Err(HistoryLimitError { field, min, max }),
            None => Ok(()),
        }
    }
}

/// A history limit outside its allowed range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("history setting `{field}` must be between {min} and {max}")]
pub struct HistoryLimitError {
    pub field: &'static str,
    pub min: u64,
    pub max: u64,
}

impl HistoryLimitError {
    pub fn code(&self) -> &'static str {
        "settings.invalid_history_limit"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum HistoryOutcome {
    Completed,
    Failed,
}

/// One history row as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistorySummary {
    pub id: Id,
    pub workspace_id: Id,
    pub request_id: Id,
    pub request_name: String,
    pub environment_id: Option<Id>,
    pub environment_name: Option<String>,
    pub started_unix_ms: i64,
    pub elapsed_us: Option<u64>,
    pub method: String,
    pub url: String,
    pub outcome: HistoryOutcome,
    pub status: Option<u16>,
    pub reason: Option<String>,
    /// Error code of a failed send.
    pub error_code: Option<String>,
    /// Full response body length, before any cut.
    pub body_len: u64,
    pub truncated: bool,
    /// Secrets were masked before storing.
    pub redacted: bool,
    pub preview: String,
}

/// The request body as it was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HistoryBody {
    None,
    Text { text: String, truncated: bool },
    Form { fields: Vec<(String, String)> },
    Multipart { parts: Vec<HistoryPart> },
    File { path: String, size: u64 },
}

/// A multipart part: a file path or a text value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryPart {
    pub name: String,
    pub file: Option<String>,
    pub text: Option<String>,
}

/// The stored response, without its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryResponse {
    pub status: u16,
    pub reason: String,
    pub version: HttpVersion,
    pub headers: Vec<(String, String)>,
    pub size: Size,
    pub timing: Option<Timing>,
    pub mime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryEntry {
    pub summary: HistorySummary,
    pub parent_id: Option<Id>,
    pub request: Request,
    pub sent: Option<SentRequest>,
    pub request_body: HistoryBody,
    pub response: Option<HistoryResponse>,
    pub warnings: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TestResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_logs: Vec<ConsoleScriptLog>,
}

/// Position after which the next page starts (newest first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryCursor {
    pub started_unix_ms: i64,
    pub id: Id,
}

/// `limit` 0 means 50; values above 200 mean 200.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryQuery {
    pub text: Option<String>,
    pub request_id: Option<Id>,
    pub before: Option<HistoryCursor>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryPage {
    pub entries: Vec<HistorySummary>,
    pub next: Option<HistoryCursor>,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum HistoryClearScope {
    Workspace,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryStats {
    pub entries: u32,
    pub bytes: u64,
}

/// `workspace_id` is `None` when every workspace changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryChanged {
    pub workspace_id: Option<Id>,
    pub revision: u64,
}

/// A history entry reopened as an unsaved request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryOpened {
    pub draft: RequestDraft,
    pub parent_id: Option<Id>,
    pub view: Option<ResponseView>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedAs {
    pub request_id: Id,
    pub warnings: Vec<Diagnostic>,
}

/// Data folder to switch to at the next start; `None` = back to the default folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PendingDataDir {
    pub target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DataDirMoved {
    pub from: String,
    pub to: String,
    pub warnings: Vec<Diagnostic>,
}

/// What happened to the data folder at start-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DataDirNotice {
    pub moved: Option<DataDirMoved>,
    pub warnings: Vec<Diagnostic>,
}
