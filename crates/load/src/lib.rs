//! Load test: many virtual users send a run target's requests for a while, and the
//! latencies, statuses and errors are summed per second. Saved load tests are kept in
//! user settings.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod drive;
mod metrics;
mod parse;
mod saved;
mod spec;

use std::future::Future;

use sendrook_engine::{CancellationToken, Engine, EngineError, mpsc};
use sendrook_model::{
    Id, LoadConfig, LoadEvent, LoadOptions, LoadPlan, LoadReport, RunTarget, SavedLoadTest,
};

pub use metrics::{LoadSummary, Metrics, Sample, evaluate_thresholds, nearest_rank};
pub use parse::{parse_duration, parse_error_rate};
pub use spec::spec_config;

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

/// Checks `config` for usable values, then against the caps (unless `no_limits`), each
/// in the order vus, rps, duration, ramp-up.
pub fn validate(config: &LoadConfig) -> Result<(), EngineError> {
    let invalid = |field: &str| {
        Err(EngineError::LoadInvalid {
            field: field.into(),
        })
    };
    if config.vus == 0 {
        return invalid("vus");
    }
    if config.rps == Some(0) {
        return invalid("rps");
    }
    if config.duration_ms == 0 {
        return invalid("duration");
    }
    if config.ramp_up_ms > config.duration_ms {
        return invalid("ramp_up");
    }
    if config.no_limits {
        return Ok(());
    }
    let capped = |field: &str, max: &str| {
        Err(EngineError::LoadCapExceeded {
            field: field.into(),
            max: max.into(),
        })
    };
    if config.vus > MAX_VUS {
        return capped("vus", &MAX_VUS.to_string());
    }
    if config.rps.is_some_and(|r| r > MAX_RPS) {
        return capped("rps", &MAX_RPS.to_string());
    }
    if config.duration_ms > MAX_DURATION_MS {
        return capped("duration", "10m");
    }
    Ok(())
}

/// Load test operations of an engine.
pub trait LoadEngine {
    /// What a load test of `target` would send, without sending anything.
    fn load_plan(
        &self,
        target: RunTarget,
        options: &LoadOptions,
    ) -> impl Future<Output = Result<LoadPlan, EngineError>> + Send;

    /// Drives `target` with `options.config`, reporting each second on `progress`.
    fn load_test(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> impl Future<Output = Result<LoadReport, EngineError>> + Send;

    /// Saved load tests of this workspace.
    fn load_tests(&self) -> Vec<SavedLoadTest>;

    /// Adds `t` to this workspace, or replaces its saved test with that id; the spec
    /// must parse and be usable.
    fn save_load_test(
        &self,
        t: SavedLoadTest,
    ) -> impl Future<Output = Result<SavedLoadTest, EngineError>> + Send;

    fn delete_load_test(&self, id: Id) -> impl Future<Output = Result<(), EngineError>> + Send;

    /// Sync wrapper over [`LoadEngine::load_test`]; refuses to run inside an async runtime.
    fn load_test_blocking(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError>;
}

impl LoadEngine for Engine {
    async fn load_plan(
        &self,
        target: RunTarget,
        options: &LoadOptions,
    ) -> Result<LoadPlan, EngineError> {
        drive::load_plan(self, target, options).await
    }

    async fn load_test(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        drive::load_test(self, target, options, progress, cancel).await
    }

    fn load_tests(&self) -> Vec<SavedLoadTest> {
        saved::load_tests(self)
    }

    async fn save_load_test(&self, t: SavedLoadTest) -> Result<SavedLoadTest, EngineError> {
        saved::save_load_test(self, t).await
    }

    async fn delete_load_test(&self, id: Id) -> Result<(), EngineError> {
        saved::delete_load_test(self, id).await
    }

    fn load_test_blocking(
        &self,
        target: RunTarget,
        options: LoadOptions,
        progress: mpsc::Sender<LoadEvent>,
        cancel: CancellationToken,
    ) -> Result<LoadReport, EngineError> {
        drive::load_test_blocking(self, target, options, progress, cancel)
    }
}
