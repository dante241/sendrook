//! Request history of the calling window's workspace: list, read, show a stored
//! response, reopen or save an entry as a request, delete.

use sendrook_model::{
    ErrorInfo, HistoryClearScope, HistoryEntry, HistoryOpened, HistoryPage, HistoryQuery, Id,
    ResponseView, SavedAs,
};
use tauri::{Manager, Runtime, WebviewWindow};

use crate::windows::{engine, tab_engine};
use crate::{AppState, error_info};

/// A page of the entries, newest first.
#[tauri::command]
#[specta::specta]
pub async fn history_list<R: Runtime>(
    window: WebviewWindow<R>,
    query: HistoryQuery,
) -> Result<HistoryPage, ErrorInfo> {
    engine(&window)?
        .history_list(query)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn history_get<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<HistoryEntry, ErrorInfo> {
    engine(&window)?.history_get(id).await.map_err(error_info)
}

/// Shows the stored response of entry `id` as the response of view `view_id` (read
/// like a tab's response); `null` for a failed send.
#[tauri::command]
#[specta::specta]
pub async fn history_view<R: Runtime>(
    window: WebviewWindow<R>,
    view_id: String,
    id: Id,
) -> Result<Option<ResponseView>, ErrorInfo> {
    let engine = tab_engine(&window, &view_id)?;
    let view = engine
        .history_view(&view_id, id)
        .await
        .map_err(error_info)?;
    if let Some(view) = &view {
        own_view(&window, &view_id, view);
    }
    Ok(view)
}

/// Opens entry `id` as an unsaved request, its stored response under view `view_id`.
#[tauri::command]
#[specta::specta]
pub async fn history_open<R: Runtime>(
    window: WebviewWindow<R>,
    view_id: String,
    id: Id,
) -> Result<HistoryOpened, ErrorInfo> {
    let engine = tab_engine(&window, &view_id)?;
    let opened = engine
        .history_open(&view_id, id)
        .await
        .map_err(error_info)?;
    if let Some(view) = &opened.view {
        own_view(&window, &view_id, view);
    }
    Ok(opened)
}

/// Saves the request of entry `id` as a new request under `parent`.
#[tauri::command]
#[specta::specta]
pub async fn history_save<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    parent: Id,
    name: Option<String>,
) -> Result<SavedAs, ErrorInfo> {
    engine(&window)?
        .history_save(id, parent, name)
        .await
        .map_err(error_info)
}

/// Saves the unsaved request `id` (opened from history) under `parent`.
#[tauri::command]
#[specta::specta]
pub async fn request_save_as<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    parent: Id,
    name: Option<String>,
) -> Result<SavedAs, ErrorInfo> {
    engine(&window)?
        .request_save_as(id, parent, name)
        .await
        .map_err(error_info)
}

/// Deletes entries `ids`; how many there were.
#[tauri::command]
#[specta::specta]
pub async fn history_delete<R: Runtime>(
    window: WebviewWindow<R>,
    ids: Vec<Id>,
) -> Result<u64, ErrorInfo> {
    engine(&window)?
        .history_delete(ids)
        .await
        .map_err(error_info)
}

/// Deletes the entries of the window's workspace, or of every workspace.
#[tauri::command]
#[specta::specta]
pub async fn history_clear<R: Runtime>(
    window: WebviewWindow<R>,
    scope: HistoryClearScope,
) -> Result<u64, ErrorInfo> {
    engine(&window)?
        .history_clear(scope)
        .await
        .map_err(error_info)
}

fn own_view<R: Runtime>(window: &WebviewWindow<R>, view_id: &str, view: &ResponseView) {
    window
        .state::<AppState>()
        .own_view(window.label(), view_id, view);
}
