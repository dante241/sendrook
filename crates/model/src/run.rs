//! Collection runner: what to run, how, and the report of a run.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    ConsoleScriptLog, Diagnostic, EnvironmentSelection, ErrorInfo, Id, SendContext, SentRequest,
    TestResult, Timing, Variables,
};

/// Position of one send in a collection run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct IterationInfo {
    /// Zero-based iteration index.
    pub index: u32,
    /// Number of iterations of the run.
    pub count: u32,
}

/// What a run sends: the whole workspace or one collection, folder or request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum RunTarget {
    Workspace,
    Item(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RunTargetKind {
    Workspace,
    Collection,
    Folder,
    Request,
}

/// The resolved target of a run; `id` is the workspace id when the target is the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunTargetInfo {
    pub kind: RunTargetKind,
    pub id: Id,
    pub name: String,
}

/// Rows of a data file; `name` is the file name without its directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunData {
    pub name: String,
    pub rows: Vec<Variables>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunOptions {
    pub context: SendContext,
    pub iterations: Option<u32>,
    pub data: Option<RunData>,
    pub delay_ms: u64,
    pub stop_on_failure: bool,
    pub folders: Vec<String>,
    pub requests: Option<Vec<Id>>,
}

/// `passed`: no error and no failed test; `failed`: a failed test and no error;
/// `error`: the send or a script failed (wins over `failed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Passed,
    Failed,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunHeader {
    pub name: String,
    pub value: String,
}

/// One send of a run, with secrets masked and without the response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunItem {
    pub request_id: Id,
    pub name: String,
    /// `"<collection> / <folder…> / <request>"`.
    pub path: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub reason: Option<String>,
    pub elapsed_us: u64,
    pub outcome: RunOutcome,
    /// Wire order; empty without a response.
    pub response_headers: Vec<RunHeader>,
    pub timing: Option<Timing>,
    pub tests: Vec<TestResult>,
    pub warnings: Vec<Diagnostic>,
    pub script_logs: Vec<ConsoleScriptLog>,
    pub sent: Option<SentRequest>,
    pub error: Option<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunIteration {
    pub index: u32,
    pub data: Variables,
    pub duration_us: u64,
    pub items: Vec<RunItem>,
}

/// `skipped` = planned sends − `requests`; the `tests*` counts cover test results only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunTotals {
    pub requests: u32,
    pub passed: u32,
    pub failed: u32,
    pub errors: u32,
    pub skipped: u32,
    pub tests: u32,
    pub tests_passed: u32,
    pub tests_failed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunReport {
    pub target: RunTargetInfo,
    /// Name of the environment used.
    pub environment: Option<String>,
    pub iteration_count: u32,
    pub data_file: Option<String>,
    pub data_rows: u32,
    pub delay_ms: u64,
    pub stop_on_failure: bool,
    pub request_ids: Vec<Id>,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
    pub duration_us: u64,
    pub iterations: Vec<RunIteration>,
    pub totals: RunTotals,
    pub cancelled: bool,
    pub stopped: bool,
    pub error: Option<Diagnostic>,
}

/// Progress of a run, sent while it runs; `RequestDone` carries the item by value
/// so the serialized event is the item itself.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunEvent {
    Started {
        total: u32,
    },
    RequestStarted {
        iteration: u32,
        index: u32,
        request_id: Id,
        name: String,
    },
    RequestDone {
        iteration: u32,
        index: u32,
        item: RunItem,
    },
    IterationDone {
        iteration: u32,
    },
    Finished {
        totals: RunTotals,
        cancelled: bool,
    },
}

/// What a run of a target would send, in run order, before it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunPlan {
    /// Path of the target relative to the workspace root, `/`-separated (`.` = workspace).
    pub target_path: String,
    pub items: Vec<RunPlanItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunPlanItem {
    pub id: Id,
    pub name: String,
    pub method: String,
    /// Location in the tree, e.g. `Users / Get`.
    pub path: String,
}

/// A data file chosen for a run: its file name and number of rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunDataPreview {
    pub name: String,
    pub rows: u32,
}

/// Run settings chosen in the runner window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunStartOptions {
    pub environment: EnvironmentSelection,
    pub iterations: u32,
    pub delay_ms: u64,
    pub stop_on_failure: bool,
    pub requests: Vec<Id>,
    pub data_path: Option<String>,
    /// Answers to prompt variables, by name.
    pub prompt_answers: BTreeMap<String, String>,
    /// Keep the answers for later sends.
    pub remember: bool,
}

/// Progress of a run started from the runner window.
// The report is sent once at the end; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RunProgress {
    Event(RunEvent),
    Completed(RunReport),
    Failed(ErrorInfo),
}

/// A report file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Junit,
    Json,
    Html,
}
