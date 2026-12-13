use sendrook_model::{
    Auth, DeleteReceipt, DescriptionView, ErrorInfo, Id, ItemConfig, KeyValue, NewItem, ParentRef,
    RequestKind, Scripts, UndoId, Variable, WorkspaceTree,
};
use tauri::{Runtime, WebviewWindow};

use crate::windows::engine;
use crate::{error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn item_create<R: Runtime>(
    window: WebviewWindow<R>,
    parent: ParentRef,
    kind: NewItem,
    name: String,
    index: Option<usize>,
    request_kind: Option<RequestKind>,
) -> Result<(Id, WorkspaceTree), ErrorInfo> {
    let engine = engine(&window)?;
    match (kind, request_kind) {
        (NewItem::Request, Some(k)) => engine.create_request(parent, &name, index, k).await,
        _ => engine.create_item(parent, kind, &name, index).await,
    }
    .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_rename<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    name: String,
) -> Result<WorkspaceTree, ErrorInfo> {
    engine(&window)?
        .rename_item(id, &name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_delete<R: Runtime>(
    window: WebviewWindow<R>,
    ids: Vec<Id>,
) -> Result<DeleteReceipt, ErrorInfo> {
    engine(&window)?
        .delete_items(&ids)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_restore<R: Runtime>(
    window: WebviewWindow<R>,
    undo: UndoId,
) -> Result<WorkspaceTree, ErrorInfo> {
    engine(&window)?
        .restore_deleted(undo)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_duplicate<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    name: String,
) -> Result<(Id, WorkspaceTree), ErrorInfo> {
    engine(&window)?
        .duplicate_item(id, &name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_move<R: Runtime>(
    window: WebviewWindow<R>,
    ids: Vec<Id>,
    parent: ParentRef,
    index: usize,
) -> Result<WorkspaceTree, ErrorInfo> {
    let engine = engine(&window)?;
    engine
        .move_items(&ids, parent, index)
        .await
        .map_err(error_info)
}

/// Absolute path of the item's file.
#[tauri::command]
#[specta::specta]
pub async fn item_path<R: Runtime>(window: WebviewWindow<R>, id: Id) -> Result<String, ErrorInfo> {
    let path = engine(&window)?.item_file(id).map_err(error_info)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Shows the item's file in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn item_reveal<R: Runtime>(window: WebviewWindow<R>, id: Id) -> Result<(), ErrorInfo> {
    let path = engine(&window)?.item_file(id).map_err(error_info)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(internal)
}

/// The Markdown description of item `id`.
#[tauri::command]
#[specta::specta]
pub async fn item_description<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<DescriptionView, ErrorInfo> {
    engine(&window)?
        .item_description(id)
        .await
        .map_err(error_info)
}

/// Writes the description of item `id` now; the last write wins.
#[tauri::command]
#[specta::specta]
pub async fn item_set_description<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    value: String,
) -> Result<DescriptionView, ErrorInfo> {
    let engine = engine(&window)?;
    engine
        .item_set_description(id, value)
        .await
        .map_err(error_info)
}

/// Variables and headers of a collection or folder.
#[tauri::command]
#[specta::specta]
pub async fn item_config_get<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<ItemConfig, ErrorInfo> {
    engine(&window)?.item_config(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn item_config_set<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    variables: Vec<Variable>,
    headers: Vec<KeyValue>,
    auth: Auth,
    expected_revision: u64,
) -> Result<ItemConfig, ErrorInfo> {
    engine(&window)?
        .set_item_config(id, variables, headers, auth, expected_revision)
        .await
        .map_err(error_info)
}

/// Replaces the scripts of a collection or folder (same revision check as the config).
#[tauri::command]
#[specta::specta]
pub async fn item_scripts_set<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    scripts: Scripts,
    expected_revision: u64,
) -> Result<ItemConfig, ErrorInfo> {
    engine(&window)?
        .set_item_scripts(id, scripts, expected_revision)
        .await
        .map_err(error_info)
}
