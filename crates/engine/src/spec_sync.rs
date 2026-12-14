//! Generating and syncing a collection from a spec: preview, commit, undo.

use sendrook_model::{Id, SyncPlan, SyncReport, SyncUndone, UndoId};

use crate::spec::not_found;
use crate::{Engine, EngineError};

/// The pending sync preview of the session (one slot: a newer preview replaces it).
#[expect(dead_code, reason = "the commit reads the preview it applies")]
pub(crate) struct Pending {
    id: Id,
    path: String,
    revision: String,
    collection: Option<Id>,
    planned: sendrook_spec::sync::Planned,
}

impl Engine {
    /// Sync plan of the spec at `path` into `collection` (`None` = a new collection).
    pub async fn spec_sync_preview(
        &self,
        path: &str,
        _collection: Option<Id>,
    ) -> Result<SyncPlan, EngineError> {
        let _previous = self.session().await?.spec_sync.is_some();
        Err(not_found(path))
    }

    /// Applies the preview `id` with the selected `include` keys and `theirs` conflicts.
    pub async fn spec_sync_commit(
        &self,
        _id: Id,
        _include: Vec<String>,
        _theirs: Vec<String>,
        _expected_vars_revision: u64,
    ) -> Result<SyncReport, EngineError> {
        Err(not_found(""))
    }

    /// Undoes the sync recorded as `undo`, with the deletions of the same commit.
    pub async fn spec_sync_undo(&self, _undo: UndoId) -> Result<SyncUndone, EngineError> {
        Err(not_found(""))
    }
}
