//! Run history of the engine's workspace: recording load runs, listing and reading runs.

use std::sync::{Arc, PoisonError};

use sendrook_model::{
    Id, LoadReport, RunKind, RunQuery, RunRecord, RunRecordOutcome, RunRecordReport,
    RunRecordSummary, RunSource, RunTarget, RunTargetKind,
};

use super::{HistoryState, now_ms};
use crate::run::label_in;
use crate::{Engine, EngineError};

/// Most recent runs of a monitor read to count its failure streak.
const STREAK_WINDOW: u32 = 200;

impl Engine {
    /// Records a finished load test; `None` without a data folder.
    pub async fn record_load_run(
        &self,
        report: &LoadReport,
    ) -> Result<Option<RunRecordSummary>, EngineError> {
        let Some(state) = self.run_store()? else {
            return Ok(None);
        };
        let target = match report.target.kind {
            RunTargetKind::Workspace => RunTarget::Workspace,
            _ => RunTarget::Item(report.target.id),
        };
        let (workspace_id, target_name) = {
            let s = self.session().await?;
            let name =
                label_in(&s.workspace, &target).unwrap_or_else(|_| report.target.name.clone());
            (s.workspace.id, name)
        };
        let outcome = if report.cancelled {
            RunRecordOutcome::Cancelled
        } else if report.error.is_some() {
            RunRecordOutcome::Error
        } else {
            RunRecordOutcome::Passed
        };
        let summary = RunRecordSummary {
            id: self.shared.ids.next(),
            workspace_id,
            kind: RunKind::Load,
            source: RunSource::Load,
            monitor_id: None,
            target_name,
            environment_name: report.environment.clone(),
            started_unix_ms: report.started_unix_ms,
            duration_us: report.elapsed_ms.saturating_mul(1000),
            outcome,
            passed: report.totals.checks_passed,
            failed: report.totals.checks_failed,
            errors: report.totals.errors,
        };
        let record = RunRecord {
            summary: summary.clone(),
            report: Some(RunRecordReport::Load(report.clone())),
            error: report.error.clone(),
        };
        self.blocking(move || state.store.insert_run(record, now_ms()))
            .await??;
        Ok(Some(summary))
    }

    /// Runs of the open workspace, newest first; none without a data folder.
    pub async fn run_history_list(
        &self,
        query: RunQuery,
    ) -> Result<Vec<RunRecordSummary>, EngineError> {
        let Some(state) = self.run_store()? else {
            return Ok(Vec::new());
        };
        let workspace_id = self.session().await?.workspace.id;
        Ok(self
            .blocking(move || state.store.list_runs(workspace_id, &query))
            .await??)
    }

    /// Run `id` of the open workspace; a run of another workspace is not found.
    pub async fn run_history_get(&self, id: Id) -> Result<RunRecord, EngineError> {
        let state = self.history()?;
        let workspace_id = self.session().await?.workspace.id;
        self.blocking(move || state.store.get_run(id))
            .await??
            .filter(|r| r.summary.workspace_id == workspace_id)
            .ok_or_else(|| EngineError::RunHistoryNotFound { id: id.to_string() })
    }

    /// Stores a monitor run and returns its failure streak: the runs of the monitor in a
    /// row, newest first, that did not pass. `None` when the run is not stored (no data
    /// folder, or history off: the caller still alerts).
    pub async fn record_run_record(
        &self,
        record: RunRecord,
        now_unix_ms: u64,
    ) -> Result<Option<u32>, EngineError> {
        let Ok(Some(state)) = self.run_store() else {
            return Ok(None);
        };
        let workspace_id = record.summary.workspace_id;
        let query = RunQuery {
            monitor_id: record.summary.monitor_id,
            kind: None,
            limit: STREAK_WINDOW,
        };
        let now = i64::try_from(now_unix_ms).unwrap_or(i64::MAX);
        let runs = self
            .blocking(move || {
                state.store.insert_run(record, now)?;
                state.store.list_runs(workspace_id, &query)
            })
            .await??;
        let streak = (runs.iter())
            .take_while(|r| r.outcome != RunRecordOutcome::Passed)
            .count();
        Ok(Some(u32::try_from(streak).unwrap_or(u32::MAX)))
    }

    /// The open run store; `None` without a data folder, an error when history is off.
    fn run_store(&self) -> Result<Option<Arc<HistoryState>>, EngineError> {
        if let Some(state) = self.shared.history_state() {
            return Ok(Some(state));
        }
        let off = (self.shared.history_off.read()).unwrap_or_else(PoisonError::into_inner);
        off.as_ref().map_or(Ok(None), |off| Err(off.error()))
    }
}
