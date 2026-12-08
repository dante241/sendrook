//! Collections and folders exported in foreign formats.

use std::path::{Path, PathBuf};

use sendrook_model::{ExportFormat, ExportSaved, Exported, Id};

use crate::{Engine, EngineError};

impl Engine {
    /// The collection or folder `id` rendered in `format`.
    pub async fn export_items(
        &self,
        _id: Id,
        _format: ExportFormat,
    ) -> Result<Exported, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// [`Engine::export_items`] written to `path`.
    pub async fn export_items_to(
        &self,
        _id: Id,
        _format: ExportFormat,
        _path: PathBuf,
    ) -> Result<ExportSaved, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// The item `path` holds: a `*.req.yaml` file → its request (as
    /// [`Engine::open_request_file`]); a directory with `_collection.yaml` or
    /// `_folder.yaml` → that collection or folder.
    pub fn open_item_path(&self, _path: &Path) -> Result<Id, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }
}
