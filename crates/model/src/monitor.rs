//! Monitors (collection runs on a schedule) and the run history they and load tests record.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Id, LoadReport, RunReport, RunTarget};

/// When a monitor runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Schedule {
    Interval {
        minutes: u32,
    },
    /// Five-field cron expression, local time.
    Cron {
        expr: String,
    },
}

/// A collection run on a schedule while the app is open, saved in user settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Monitor {
    pub id: Id,
    pub workspace_id: Id,
    pub root: String,
    pub name: String,
    pub target: RunTarget,
    /// Workspace-relative path of the target, shown when the target no longer exists.
    pub target_path: String,
    /// Environment name or id; `None` = no environment.
    pub environment: Option<String>,
    pub schedule: Schedule,
    pub notify: bool,
    pub enabled: bool,
    /// Failure alerts are held back until this Unix time in milliseconds.
    pub mute_until_ms: Option<u64>,
}

/// A monitor with its target label, last run and next run time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MonitorStatus {
    pub monitor: Monitor,
    pub target_label: String,
    pub last: Option<RunRecordSummary>,
    pub next_unix_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Collection,
    Load,
}

/// What started a recorded run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RunSource {
    Runner,
    Monitor,
    Load,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RunRecordOutcome {
    Passed,
    Failed,
    Error,
    Cancelled,
}

/// One row of the run history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunRecordSummary {
    pub id: Id,
    pub workspace_id: Id,
    pub kind: RunKind,
    pub source: RunSource,
    pub monitor_id: Option<Id>,
    pub target_name: String,
    pub environment_name: Option<String>,
    pub started_unix_ms: u64,
    pub duration_us: u64,
    pub outcome: RunRecordOutcome,
    /// Collection: tests passed; load: checks passed.
    pub passed: u32,
    /// Collection: tests failed; load: checks failed.
    pub failed: u32,
    /// Collection: items with an error; load: request errors.
    pub errors: u32,
}

/// The report kept with a recorded run.
// Reports are read one at a time; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "report", rename_all = "snake_case")]
pub enum RunRecordReport {
    Collection(RunReport),
    Load(LoadReport),
}

/// A recorded run; `report` is `None` when the run could not start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunRecord {
    pub summary: RunRecordSummary,
    pub report: Option<RunRecordReport>,
    pub error: Option<Diagnostic>,
}

/// Filter of the run history of one workspace; `limit` 0 means the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunQuery {
    pub monitor_id: Option<Id>,
    pub kind: Option<RunKind>,
    pub limit: u32,
}

/// A monitor run failed and should be shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MonitorFailed {
    pub monitor_id: Id,
    pub run_id: Id,
    pub name: String,
    pub error: ErrorInfo,
}

/// A monitor run finished and was recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MonitorRan {
    pub monitor_id: Id,
    pub run: RunRecordSummary,
}
