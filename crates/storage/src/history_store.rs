//! The history database port: what the engine needs from a history store, and its
//! SQLite implementation on [`History`].

use std::path::Path;

use sendrook_model::{
    HistoryEntry, HistoryPage, HistoryQuery, HistorySettings, HistoryStats, HistorySummary, Id,
    RunQuery, RunRecord, RunRecordSummary,
};

use crate::{History, NewEntry, NewRun, StoreError, StoredBody};

/// The history database as the engine uses it; tests inject a failing one through
/// the engine's `with_history_store`.
pub trait HistoryStore: Send + Sync {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError>;
    fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError>;
    fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError>;
    fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError>;
    /// The first `max` bytes of the stored response body.
    fn body_head(&self, id: Id, max: usize) -> Result<Option<StoredBody>, StoreError> {
        let mut body = self.body(id)?;
        if let Some(b) = &mut body {
            b.bytes.truncate(max);
        }
        Ok(body)
    }
    fn delete(&self, ids: &[Id]) -> Result<u64, StoreError>;
    fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError>;
    fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError>;
    fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError>;
    fn count(&self) -> Result<u64, StoreError>;
    fn backup_to(&self, path: &Path) -> Result<(), StoreError>;
    fn revision(&self) -> u64;
    /// Stores a recorded run and prunes old runs; stores without a run table keep nothing.
    fn insert_run(&self, _run: RunRecord, _now_ms: i64) -> Result<(), StoreError> {
        Ok(())
    }
    /// Recorded runs of `workspace_id`, newest first.
    fn list_runs(
        &self,
        _workspace_id: Id,
        _query: &RunQuery,
    ) -> Result<Vec<RunRecordSummary>, StoreError> {
        Ok(Vec::new())
    }
    fn get_run(&self, _id: Id) -> Result<Option<RunRecord>, StoreError> {
        Ok(None)
    }
}

impl HistoryStore for History {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
        History::insert(self, entry, limits, now_ms)
    }

    fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError> {
        History::list(self, workspace_id, query)
    }

    fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError> {
        History::get(self, id)
    }

    fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError> {
        History::body(self, id)
    }

    fn body_head(&self, id: Id, max: usize) -> Result<Option<StoredBody>, StoreError> {
        History::body_head(self, id, max)
    }

    fn delete(&self, ids: &[Id]) -> Result<u64, StoreError> {
        History::delete(self, ids)
    }

    fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError> {
        History::clear(self, workspace_id)
    }

    fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError> {
        History::prune(self, now_ms, limits)
    }

    fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError> {
        History::stats(self, workspace_id)
    }

    fn count(&self) -> Result<u64, StoreError> {
        History::count(self)
    }

    fn backup_to(&self, path: &Path) -> Result<(), StoreError> {
        History::backup_to(self, path)
    }

    fn revision(&self) -> u64 {
        History::revision(self)
    }

    fn insert_run(&self, run: RunRecord, now_ms: i64) -> Result<(), StoreError> {
        let report_json = run.report.as_ref().map(serde_json::to_string).transpose()?;
        let error_json = run.error.as_ref().map(serde_json::to_string).transpose()?;
        let run = NewRun {
            summary: run.summary,
            report_json,
            error_json,
        };
        History::insert_run(self, run, now_ms)
    }

    fn list_runs(
        &self,
        workspace_id: Id,
        query: &RunQuery,
    ) -> Result<Vec<RunRecordSummary>, StoreError> {
        History::list_runs(self, workspace_id, query)
    }

    fn get_run(&self, id: Id) -> Result<Option<RunRecord>, StoreError> {
        History::get_run(self, id)
    }
}
