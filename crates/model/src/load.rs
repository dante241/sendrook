//! Load test: configuration, per-second buckets, totals, thresholds and the report.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, ErrorInfo, Id, RunTarget, RunTargetInfo, SendContext};

/// How hard and how long a load test drives its target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadConfig {
    pub vus: u32,
    /// Target requests per second over all VUs; `None` = as fast as the VUs go.
    pub rps: Option<u32>,
    pub duration_ms: u64,
    pub ramp_up_ms: u64,
    /// Lifts the caps on VUs, RPS and duration.
    pub no_limits: bool,
}

/// Pass/fail limits checked at the end of a load test.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadThresholds {
    pub max_error_rate_pct: Option<f64>,
    pub max_p95_ms: Option<u64>,
}

/// Everything a load test needs besides its target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadOptions {
    pub config: LoadConfig,
    pub thresholds: LoadThresholds,
    /// Folder names to keep, as for a run.
    pub folders: Vec<String>,
    pub context: SendContext,
}

/// A request a load test sends; `url` is the saved template with secrets masked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadTargetRequest {
    pub id: Id,
    pub name: String,
    pub method: String,
    pub url: String,
}

/// What a load test would send, checked before anything is sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadPlan {
    pub target: RunTargetInfo,
    pub requests: Vec<LoadTargetRequest>,
    pub warnings: Vec<Diagnostic>,
}

/// One time slice of a load test (latencies in microseconds).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadBucket {
    pub at_ms: u64,
    pub width_ms: u64,
    pub requests: u32,
    pub errors: u32,
    pub dropped: u32,
    pub vus: u32,
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
    pub status_2xx: u32,
    pub status_3xx: u32,
    pub status_4xx: u32,
    pub status_5xx: u32,
}

/// Totals of a whole load test; `error_rate` in percent, `rps` in requests per second.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadTotals {
    pub requests: u32,
    pub errors: u32,
    pub dropped: u32,
    pub checks_passed: u32,
    pub checks_failed: u32,
    pub error_rate: f64,
    pub rps: f64,
    pub min_us: u32,
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
    pub max_us: u32,
}

/// How often an error code occurred.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ErrorCount {
    pub code: String,
    pub count: u32,
}

/// The measure a threshold limits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum LoadThresholdKind {
    ErrorRate,
    P95,
}

/// A checked threshold: `error_rate` in percent, `p95` in milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThresholdResult {
    pub kind: LoadThresholdKind,
    pub limit: f64,
    pub actual: f64,
    pub passed: bool,
}

/// A labelled mark on a chart's time axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AxisTick {
    pub at_ms: u64,
    pub label: String,
}

/// Scale and ticks of a load chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChartAxis {
    pub y_max: f64,
    pub y_ticks: Vec<f64>,
    pub x_ticks: Vec<AxisTick>,
}

/// The result of a load test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadReport {
    pub target: RunTargetInfo,
    pub environment: Option<String>,
    pub config: LoadConfig,
    pub requests: Vec<LoadTargetRequest>,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
    pub elapsed_ms: u64,
    pub totals: LoadTotals,
    pub connect_p50_us: u32,
    pub tls_p50_us: u32,
    pub buckets: Vec<LoadBucket>,
    pub errors_by_code: Vec<ErrorCount>,
    pub thresholds: Vec<ThresholdResult>,
    pub warnings: Vec<Diagnostic>,
    pub axis: ChartAxis,
    pub cancelled: bool,
    pub error: Option<Diagnostic>,
}

/// Progress of a load test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LoadEvent {
    Started {
        requests: u32,
        warnings: Vec<Diagnostic>,
    },
    Tick(LoadBucket),
    Completed {
        totals: LoadTotals,
        cancelled: bool,
    },
}

/// Load test settings as typed in the GUI; parsed into a `LoadConfig` by the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadSpec {
    pub vus: String,
    pub rps: String,
    pub duration: String,
    pub ramp_up: String,
    /// Environment name or id, as for `--env`; `None` = no environment.
    pub environment: Option<String>,
}

/// A load test saved in user settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedLoadTest {
    pub id: Id,
    pub workspace_id: Id,
    pub root: String,
    pub name: String,
    pub target: RunTarget,
    /// Workspace-relative path of the target, shown when the target no longer exists.
    pub target_path: String,
    pub spec: LoadSpec,
}

/// Section of the load test window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum LoadTestSection {
    Load,
    Monitors,
}

/// What the load test window shows when it opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadTestOpen {
    pub target: Option<RunTarget>,
    pub section: LoadTestSection,
    pub monitor_id: Option<Id>,
    pub run_id: Option<Id>,
}

/// Progress of a load test started from the load test window.
// The report is sent once at the end; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum LoadProgress {
    Event { event: LoadEvent, axis: ChartAxis },
    Completed(LoadReport),
    Failed(ErrorInfo),
}

/// A load report file in the workspace report folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReportFile {
    pub name: String,
    pub modified_unix_ms: u64,
    pub size: u64,
}
