use std::path::PathBuf;

use sendrook_model::{ErrorInfo, Id, ImportBatch, ImportReport, ParentRef};
use tauri::{AppHandle, Runtime, State, WebviewWindow};

use crate::windows::{emit, engine};
use crate::{AppState, error_info, internal};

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
/// change reaches every window as `workspace://changed`, like `item_create`. An import
/// that drops the workspace's trust changes the user settings: every window then gets
/// the new snapshot as `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn import_commit<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
    id: Id,
    parent: ParentRef,
    include: Vec<String>,
    expected_vars_revision: u64,
) -> Result<ImportReport, ErrorInfo> {
    let before = state.idle.user_settings_snapshot().revision;
    let report = engine(&window)?
        .import_commit(id, parent, include, expected_vars_revision)
        .await
        .map_err(error_info)?;
    let after = state.idle.user_settings_snapshot();
    if after.revision != before {
        emit(&app, "settings://changed", &after).map_err(internal)?;
    }
    Ok(report)
}
