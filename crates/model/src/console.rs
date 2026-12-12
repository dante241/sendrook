//! Request console: a bounded, redacted log of sends across windows.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Id, SentRequest, Size, Timing};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ConsoleOutcome {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ConsoleLevel {
    Log,
    Info,
    Warn,
    Error,
}

/// A body preview; `text` is `None` when `omitted` (binary or over the limit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsolePreview {
    pub text: Option<String>,
    pub original_bytes: u64,
    pub truncated: bool,
    pub omitted: bool,
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleScriptLog {
    pub level: ConsoleLevel,
    pub text: String,
    pub elapsed_us: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleResponse {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub size: Size,
    pub timing: Timing,
    pub body: ConsolePreview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleEntry {
    pub id: Id,
    pub workspace_id: Option<Id>,
    pub workspace_name: String,
    pub request_id: Id,
    pub request_name: String,
    pub tab_id: Option<String>,
    pub started_unix_ms: u64,
    pub elapsed_us: Option<u64>,
    pub method: String,
    pub url: String,
    pub outcome: ConsoleOutcome,
    pub sent: Option<SentRequest>,
    pub response: Option<ConsoleResponse>,
    pub error: Option<ErrorInfo>,
    pub warnings: Vec<Diagnostic>,
    pub script_logs: Vec<ConsoleScriptLog>,
    pub redacted: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleSummary {
    pub id: Id,
    pub request_id: Id,
    pub workspace_name: String,
    pub request_name: String,
    pub started_unix_ms: u64,
    pub method: String,
    pub url: String,
    pub outcome: ConsoleOutcome,
    pub status: Option<u16>,
    pub elapsed_us: Option<u64>,
    pub error_code: Option<String>,
    pub warning_count: u32,
    pub truncated: bool,
    /// The entry's (redacted) script logs, for the console's script lines.
    pub script_logs: Vec<ConsoleScriptLog>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleFilter {
    pub query: String,
    pub outcome: Option<ConsoleOutcome>,
    pub level: Option<ConsoleLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleSnapshot {
    pub revision: u64,
    pub entries: Vec<ConsoleSummary>,
    pub retained_bytes: u64,
    pub evicted_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConsoleChanged {
    pub revision: u64,
}
