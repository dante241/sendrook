//! Monitors of Sendrook: saved monitors kept in user settings, their schedules, and
//! running a monitor once with the run recorded in the engine's run history.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod run;
mod saved;
mod schedule;

use std::future::Future;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{Diagnostic, Id, Monitor};

pub use run::MonitorRun;
pub use schedule::{MAX_INTERVAL_MINUTES, next_fire, next_fire_in, validate};

/// Monitor operations of an engine.
pub trait MonitorEngine {
    /// Monitors of this workspace.
    fn monitors(&self) -> Vec<Monitor>;

    /// Monitors of every workspace, for the scheduler.
    fn all_monitors(&self) -> Vec<Monitor>;

    /// Adds `m` to this workspace, or replaces its monitor with that id; the schedule
    /// must be valid.
    fn save_monitor(&self, m: Monitor)
    -> impl Future<Output = Result<Monitor, EngineError>> + Send;

    fn delete_monitor(&self, id: Id) -> impl Future<Output = Result<(), EngineError>> + Send;

    /// Holds back failure alerts of this workspace's monitor `id` until `until_unix_ms`.
    fn mute_monitor(
        &self,
        id: Id,
        until_unix_ms: u64,
    ) -> impl Future<Output = Result<(), EngineError>> + Send;

    /// Holds back failure alerts of the saved monitor `m`, in whichever workspace it
    /// belongs to, until `until_unix_ms`.
    fn mute_saved_monitor(&self, m: &Monitor, until_unix_ms: u64) -> Result<(), EngineError>;

    /// Runs `m` once; `Err` only on an internal error, a failed run is in the record.
    fn run_monitor(
        &self,
        m: &Monitor,
        now_unix_ms: u64,
    ) -> impl Future<Output = Result<MonitorRun, EngineError>> + Send;

    /// Records a monitor run that could not start.
    fn record_monitor_failure(
        &self,
        m: &Monitor,
        error: Diagnostic,
        now_unix_ms: u64,
    ) -> impl Future<Output = Result<MonitorRun, EngineError>> + Send;
}

impl MonitorEngine for Engine {
    fn monitors(&self) -> Vec<Monitor> {
        saved::monitors(self)
    }

    fn all_monitors(&self) -> Vec<Monitor> {
        saved::all_monitors(self)
    }

    async fn save_monitor(&self, m: Monitor) -> Result<Monitor, EngineError> {
        saved::save_monitor(self, m).await
    }

    async fn delete_monitor(&self, id: Id) -> Result<(), EngineError> {
        saved::delete_monitor(self, id).await
    }

    async fn mute_monitor(&self, id: Id, until_unix_ms: u64) -> Result<(), EngineError> {
        saved::mute_monitor(self, id, until_unix_ms).await
    }

    fn mute_saved_monitor(&self, m: &Monitor, until_unix_ms: u64) -> Result<(), EngineError> {
        saved::mute_saved_monitor(self, m, until_unix_ms)
    }

    async fn run_monitor(&self, m: &Monitor, now_unix_ms: u64) -> Result<MonitorRun, EngineError> {
        run::run_monitor(self, m, now_unix_ms).await
    }

    async fn record_monitor_failure(
        &self,
        m: &Monitor,
        error: Diagnostic,
        now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        run::record_monitor_failure(self, m, error, now_unix_ms).await
    }
}
