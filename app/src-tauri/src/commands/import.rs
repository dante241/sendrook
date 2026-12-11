use std::path::PathBuf;

use sendrook_model::{ErrorInfo, Id, ImportBatch, ImportReport, ParentRef};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Parses the files and folders at `paths` into one pending batch; nothing is written yet.
#[tauri::command]
#[specta::specta]
pub async fn import_preview_paths<R: Runtime>(
    window: WebviewWindow<R>,
    paths: Vec<String>,
) -> Result<ImportBatch, ErrorInfo> {
    engine(&window)?
        .import_preview_paths(paths.into_iter().map(PathBuf::from).collect())
        .await
        .map_err(error_info)
}

/// Parses pasted `text` (a cURL command, collection or spec) into a one-source batch.
#[tauri::command]
#[specta::specta]
pub async fn import_preview_text<R: Runtime>(
    window: WebviewWindow<R>,
    text: String,
) -> Result<ImportBatch, ErrorInfo> {
    engine(&window)?
        .import_preview_text(text)
        .await
        .map_err(error_info)
}

/// Writes the items `include` (keys) of the pending batch `id` under `parent`; the tree
/// change reaches every window as `workspace://changed`, like `item_create`.
#[tauri::command]
#[specta::specta]
pub async fn import_commit<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    parent: ParentRef,
    include: Vec<String>,
    expected_vars_revision: u64,
) -> Result<ImportReport, ErrorInfo> {
    engine(&window)?
        .import_commit(id, parent, include, expected_vars_revision)
        .await
        .map_err(error_info)
}
