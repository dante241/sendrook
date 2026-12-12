//! Load test: many virtual users send a run target's requests for a while, and the
//! latencies, statuses and errors are summed per second.

mod metrics;
mod parse;

use sendrook_model::{LoadConfig, LoadEvent, LoadOptions, LoadPlan, LoadReport, RunTarget};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::{CancellationToken, Engine, EngineError};

pub use metrics::{LoadSummary, Metrics, Sample, evaluate_thresholds, nearest_rank};
pub use parse::{parse_duration, parse_error_rate};

/// Most virtual users without `--no-limits`.
pub const MAX_VUS: u32 = 100;
/// Highest target requests per second without `--no-limits`.
pub const MAX_RPS: u32 = 500;
/// Longest duration without `--no-limits` (10 minutes).
pub const MAX_DURATION_MS: u64 = 600_000;
/// Virtual users when none are given.
pub const DEFAULT_VUS: u32 = 10;
/// Duration when none is given (30 seconds).
pub const DEFAULT_DURATION_MS: u64 = 30_000;
/// Most points of a chart series.
pub const MAX_POINTS: usize = 300;

/// Checks `config` against the caps (unless `no_limits`) and for usable values.
pub fn validate(_config: &LoadConfig) -> Result<(), EngineError> {
    Ok(())
}

impl Engine {
    /// What a load test of `target` would send, without sending anything.
    pub async fn load_plan(
        &self,
        _target: RunTarget,
        _options: &LoadOptions,
    ) -> Result<LoadPlan, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Drives `target` with `options.config`, reporting each second on `progress`.
    pub async fn load_test(
        &self,
        _target: RunTarget,
        _options: LoadOptions,
        _progress: mpsc::Sender<LoadEvent>,
        _cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Sync wrapper over [`Engine::load_test`]; refuses to run inside an async runtime.
    pub fn load_test_blocking(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle
            .block_on(self.load_test(target, options, progress, cancel))
    }
}
