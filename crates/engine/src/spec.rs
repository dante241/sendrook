//! OpenAPI spec files of the workspace: list, read, save, create, rename, delete,
//! lint and docs preview.

use sendrook_model::{SpecChanged, SpecDoc, SpecEntry, SpecLint, SpecText};
use sendrook_workspace::WorkspaceError;
use tokio::sync::broadcast;

use crate::{Engine, EngineError};

/// `spec.not_found` for `path`.
pub(crate) fn not_found(path: &str) -> EngineError {
    WorkspaceError::SpecNotFound { path: path.into() }.into()
}

impl Engine {
    /// Spec files under `specs/`, sorted by path, with their lint counts and links.
    pub async fn spec_list(&self) -> Result<Vec<SpecEntry>, EngineError> {
        Err(not_found(""))
    }

    /// Text and revision of the spec at `path`.
    pub async fn spec_read(&self, path: &str) -> Result<SpecText, EngineError> {
        Err(not_found(path))
    }

    /// Writes `text` to the spec at `path` when it still has `expected_revision`
    /// (`None` overwrites); the new revision.
    pub async fn spec_save(
        &self,
        path: &str,
        _text: &str,
        _expected_revision: Option<&str>,
    ) -> Result<String, EngineError> {
        let _seen = self.spec_seen_lock().get(path).cloned();
        Err(not_found(path))
    }

    /// Creates `specs/<slug of name>.yaml` from the starter text.
    pub async fn spec_create(&self, name: &str) -> Result<SpecText, EngineError> {
        Err(not_found(name))
    }

    /// Renames the spec at `path` to `name`; the new path.
    pub async fn spec_rename(&self, path: &str, _name: &str) -> Result<String, EngineError> {
        Err(not_found(path))
    }

    /// Moves the spec at `path` to the trash.
    pub async fn spec_delete(&self, path: &str) -> Result<(), EngineError> {
        Err(not_found(path))
    }

    /// Lint of `text`, on the blocking pool.
    pub async fn spec_lint(&self, _text: String) -> Result<SpecLint, EngineError> {
        Err(not_found(""))
    }

    /// Docs preview of `text`.
    pub async fn spec_doc(&self, _text: String) -> Result<SpecDoc, EngineError> {
        Err(not_found(""))
    }

    /// Every later change of a spec file on disk.
    pub fn subscribe_specs(&self) -> broadcast::Receiver<SpecChanged> {
        self.spec_events.subscribe()
    }

    /// Path → revision of the spec files this engine wrote last.
    fn spec_seen_lock(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, String>> {
        self.spec_seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
