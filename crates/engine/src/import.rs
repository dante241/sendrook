//! Foreign files imported into the workspace: preview, then commit.

use std::path::PathBuf;

use sendrook_model::{Id, ImportPreview, ImportReport, ParentRef};

use crate::{Engine, EngineError};

impl Engine {
    /// Parses `bytes` (format detected, `file_name` breaks ties) and keeps the
    /// result pending under the returned preview id.
    pub async fn import_preview(
        &self,
        _bytes: Vec<u8>,
        _file_name: String,
    ) -> Result<ImportPreview, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// [`Engine::import_preview`] of the file at `path`.
    pub async fn import_preview_file(&self, _path: PathBuf) -> Result<ImportPreview, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// [`Engine::import_preview`] of pasted `text`.
    pub async fn import_preview_text(&self, _text: String) -> Result<ImportPreview, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Writes the pending preview `id` under `parent`.
    pub async fn import_commit(
        &self,
        _id: Id,
        _parent: ParentRef,
        _expected_vars_revision: u64,
    ) -> Result<ImportReport, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }
}
