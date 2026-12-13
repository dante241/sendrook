//! Running a monitor once and recording the run, and the display label of a run target.

use sendrook_model::{Diagnostic, Monitor, RunRecordSummary, RunTarget};

use crate::{Engine, EngineError};

/// Result of one monitor run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRun {
    pub summary: RunRecordSummary,
    /// The run was written to the run history (`false` without a data folder).
    pub recorded: bool,
    pub failed: bool,
    /// Failed runs in a row of this monitor, this one included; 0 when it passed.
    pub streak: u32,
    /// First non-2xx status of a failed item, or the error code.
    pub cause: String,
}

impl Engine {
    /// Runs `m` once; `Err` only on an internal error, a failed run is in the record.
    pub async fn run_monitor(
        &self,
        _m: &Monitor,
        _now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Records a monitor run that could not start.
    pub async fn record_monitor_failure(
        &self,
        _m: &Monitor,
        _error: Diagnostic,
        _now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Names from the collection down to the target, joined with ` › `.
    pub fn target_label(&self, _target: &RunTarget) -> Result<String, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }
}
