//! Run history of the engine's workspace: recording load runs, listing and reading runs.

use sendrook_model::{Id, LoadReport, RunQuery, RunRecord, RunRecordSummary};

use crate::{Engine, EngineError};

impl Engine {
    /// Records a finished load test; `None` without a data folder.
    pub async fn record_load_run(
        &self,
        _report: &LoadReport,
    ) -> Result<Option<RunRecordSummary>, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn run_history_list(
        &self,
        _query: RunQuery,
    ) -> Result<Vec<RunRecordSummary>, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn run_history_get(&self, _id: Id) -> Result<RunRecord, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }
}
