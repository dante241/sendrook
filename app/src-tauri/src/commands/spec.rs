//! OpenAPI spec files of the workspace for the API Design window: list, read, save,
//! create, rename, delete, lint, docs preview and the sync of a collection from a spec.
//! Changes of a spec file on disk arrive as `spec://changed` (`SpecChanged`).

use sendrook_model::{
    ErrorInfo, Id, SpecDoc, SpecEntry, SpecLint, SpecText, SyncPlan, SyncReport, SyncUndone, UndoId,
};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Spec files under `specs/`, sorted by path, with their lint counts and links.
#[tauri::command]
#[specta::specta]
pub async fn spec_list<R: Runtime>(window: WebviewWindow<R>) -> Result<Vec<SpecEntry>, ErrorInfo> {
    engine(&window)?.spec_list().await.map_err(error_info)
}

/// Text and revision of the spec at `path`.
#[tauri::command]
#[specta::specta]
pub async fn spec_read<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<SpecText, ErrorInfo> {
    engine(&window)?.spec_read(&path).await.map_err(error_info)
}

/// Writes `text` to the spec at `path` when it still has `expected_revision` (`None`
/// overwrites); the new revision.
#[tauri::command]
#[specta::specta]
pub async fn spec_save<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    text: String,
    expected_revision: Option<String>,
) -> Result<String, ErrorInfo> {
    engine(&window)?
        .spec_save(&path, &text, expected_revision.as_deref())
        .await
        .map_err(error_info)
}

/// Creates `specs/<slug of name>.yaml` from the starter text.
#[tauri::command]
#[specta::specta]
pub async fn spec_create<R: Runtime>(
    window: WebviewWindow<R>,
    name: String,
) -> Result<SpecText, ErrorInfo> {
    engine(&window)?
        .spec_create(&name)
        .await
        .map_err(error_info)
}

/// Renames the spec at `path` to `name`; the new path.
#[tauri::command]
#[specta::specta]
pub async fn spec_rename<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    name: String,
) -> Result<String, ErrorInfo> {
    engine(&window)?
        .spec_rename(&path, &name)
        .await
        .map_err(error_info)
}

/// Moves the spec at `path` to the trash.
#[tauri::command]
#[specta::specta]
pub async fn spec_delete<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .spec_delete(&path)
        .await
        .map_err(error_info)
}

/// Lint of `text` (the editor buffer, saved or not).
#[tauri::command]
#[specta::specta]
pub async fn spec_lint<R: Runtime>(
    window: WebviewWindow<R>,
    text: String,
) -> Result<SpecLint, ErrorInfo> {
    engine(&window)?.spec_lint(text).await.map_err(error_info)
}

/// Docs preview of `text`.
#[tauri::command]
#[specta::specta]
pub async fn spec_doc<R: Runtime>(
    window: WebviewWindow<R>,
    text: String,
) -> Result<SpecDoc, ErrorInfo> {
    engine(&window)?.spec_doc(text).await.map_err(error_info)
}

/// Sync plan of the spec at `path` into `collection` (`None` = a new collection).
#[tauri::command]
#[specta::specta]
pub async fn spec_sync_preview<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    collection: Option<Id>,
) -> Result<SyncPlan, ErrorInfo> {
    engine(&window)?
        .spec_sync_preview(&path, collection)
        .await
        .map_err(error_info)
}

/// Applies the preview `id` with the selected `include` keys and `theirs` conflicts; the
/// tree change reaches every window of the workspace as `workspace://changed`.
#[tauri::command]
#[specta::specta]
pub async fn spec_sync_commit<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    include: Vec<String>,
    theirs: Vec<String>,
    expected_vars_revision: u64,
) -> Result<SyncReport, ErrorInfo> {
    engine(&window)?
        .spec_sync_commit(id, include, theirs, expected_vars_revision)
        .await
        .map_err(error_info)
}

/// Undoes the sync recorded as `undo`, with the deletions of the same commit.
#[tauri::command]
#[specta::specta]
pub async fn spec_sync_undo<R: Runtime>(
    window: WebviewWindow<R>,
    undo: UndoId,
) -> Result<SyncUndone, ErrorInfo> {
    engine(&window)?
        .spec_sync_undo(undo)
        .await
        .map_err(error_info)
}
