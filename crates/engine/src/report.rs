//! Machine-readable reports of runs and single sends (JSON, JUnit XML).

use std::path::{Path, PathBuf};

use sendrook_model::{Id, RunReport, SendContext};
use tokio::runtime::Handle;

use crate::{CancellationToken, Engine, EngineError};

/// `schema` of a run report document.
pub const RUN_SCHEMA: &str = "sendrook.run/1";
/// `schema` of a single send document.
pub const SEND_SCHEMA: &str = "sendrook.send/1";

/// A report file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Junit,
    Json,
}

/// `report` as a `sendrook.run/1` document.
pub fn run_json(_report: &RunReport) -> serde_json::Value {
    serde_json::Value::Null
}

/// A `sendrook.run/1` document for a run that failed before sending anything.
pub fn run_error_json(_error: &EngineError) -> serde_json::Value {
    serde_json::Value::Null
}

/// `report` as JUnit XML.
pub fn run_junit(_report: &RunReport) -> String {
    String::new()
}

/// `dir/<slug of target_name>-<YYYYMMDD-HHMMSS UTC>.<xml|json>`.
pub fn default_report_path(
    dir: &Path,
    _target_name: &str,
    _unix_ms: u64,
    _kind: ReportKind,
) -> PathBuf {
    dir.to_path_buf()
}

impl Engine {
    /// Sends request `id` and returns the result as a `sendrook.send/1` document.
    pub async fn send_json(
        &self,
        _id: Id,
        _ctx: SendContext,
        _cancel: CancellationToken,
    ) -> Result<serde_json::Value, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Sync wrapper over [`Engine::send_json`]; refuses to run inside an async runtime.
    pub fn send_json_blocking(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.send_json(id, ctx, cancel))
    }
}
