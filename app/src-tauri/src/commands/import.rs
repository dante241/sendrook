use std::path::PathBuf;

use sendrook_model::{ErrorInfo, Id, ImportPreview, ImportReport, ParentRef};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Parses the file at `path` and keeps it pending; nothing is written yet.
#[tauri::command]
#[specta::specta]
pub async fn import_preview_file<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<ImportPreview, ErrorInfo> {
    engine(&window)?
        .import_preview_file(PathBuf::from(path))
        .await
        .map_err(error_info)
}

/// Parses pasted `text` (a cURL command, collection or spec) and keeps it pending.
#[tauri::command]
#[specta::specta]
pub async fn import_preview_text<R: Runtime>(
    window: WebviewWindow<R>,
    text: String,
) -> Result<ImportPreview, ErrorInfo> {
    engine(&window)?
        .import_preview_text(text)
        .await
        .map_err(error_info)
}

/// Writes the pending preview `id` under `parent`; the tree change reaches every
/// window as `workspace://changed`, like `item_create`.
#[tauri::command]
#[specta::specta]
pub async fn import_commit<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    parent: ParentRef,
    expected_vars_revision: u64,
) -> Result<ImportReport, ErrorInfo> {
    engine(&window)?
        .import_commit(id, parent, expected_vars_revision)
        .await
        .map_err(error_info)
}
