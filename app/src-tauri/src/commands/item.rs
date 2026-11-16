use sendrook_model::{
    DeleteReceipt, DescriptionView, ErrorInfo, Id, NewItem, ParentRef, UndoId, WorkspaceTree,
};
use tauri::State;

use crate::{AppState, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn item_create(
    state: State<'_, AppState>,
    parent: ParentRef,
    kind: NewItem,
    name: String,
    index: Option<usize>,
) -> Result<(Id, WorkspaceTree), ErrorInfo> {
    let engine = &state.engine;
    engine
        .create_item(parent, kind, &name, index)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_rename(
    state: State<'_, AppState>,
    id: Id,
    name: String,
) -> Result<WorkspaceTree, ErrorInfo> {
    state
        .engine
        .rename_item(id, &name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_delete(
    state: State<'_, AppState>,
    ids: Vec<Id>,
) -> Result<DeleteReceipt, ErrorInfo> {
    state.engine.delete_items(&ids).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_restore(
    state: State<'_, AppState>,
    undo: UndoId,
) -> Result<WorkspaceTree, ErrorInfo> {
    state.engine.restore_deleted(undo).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_duplicate(
    state: State<'_, AppState>,
    id: Id,
    name: String,
) -> Result<(Id, WorkspaceTree), ErrorInfo> {
    state
        .engine
        .duplicate_item(id, &name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_move(
    state: State<'_, AppState>,
    ids: Vec<Id>,
    parent: ParentRef,
    index: usize,
) -> Result<WorkspaceTree, ErrorInfo> {
    let engine = &state.engine;
    engine
        .move_items(&ids, parent, index)
        .await
        .map_err(error_info)
}

/// Absolute path of the item's file.
#[tauri::command]
#[specta::specta]
pub async fn item_path(state: State<'_, AppState>, id: Id) -> Result<String, ErrorInfo> {
    let path = state.engine.item_file(id).map_err(error_info)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Shows the item's file in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn item_reveal(state: State<'_, AppState>, id: Id) -> Result<(), ErrorInfo> {
    let path = state.engine.item_file(id).map_err(error_info)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(internal)
}

/// The Markdown description of item `id`.
#[tauri::command]
#[specta::specta]
pub async fn item_description(
    state: State<'_, AppState>,
    id: Id,
) -> Result<DescriptionView, ErrorInfo> {
    state.engine.item_description(id).await.map_err(error_info)
}

/// Writes the description of item `id` now; the last write wins.
#[tauri::command]
#[specta::specta]
pub async fn item_set_description(
    state: State<'_, AppState>,
    id: Id,
    value: String,
) -> Result<DescriptionView, ErrorInfo> {
    let engine = &state.engine;
    engine
        .item_set_description(id, value)
        .await
        .map_err(error_info)
}
