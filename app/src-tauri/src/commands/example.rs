use sendrook_model::{
    ErrorInfo, ExampleDeleteReceipt, ExampleSaved, ExampleSummary, Id, ResponseRef, ResponseView,
    UndoId,
};
use tauri::{Manager, Runtime, WebviewWindow};

use crate::windows::{engine, tab_engine};
use crate::{AppState, error_info};

/// Saves response `source` as an example of request `request_id`; sensitive headers
/// are dropped unless `keep_sensitive`.
#[tauri::command]
#[specta::specta]
pub async fn example_save<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
    source: ResponseRef,
    name: String,
    keep_sensitive: bool,
) -> Result<ExampleSaved, ErrorInfo> {
    engine(&window)?
        .example_save(request_id, source, name, keep_sensitive)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_list<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
) -> Result<Vec<ExampleSummary>, ErrorInfo> {
    engine(&window)?
        .example_list(request_id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_rename<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    name: String,
) -> Result<ExampleSummary, ErrorInfo> {
    engine(&window)?
        .example_rename(id, name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_delete<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<ExampleDeleteReceipt, ErrorInfo> {
    engine(&window)?
        .example_delete(id)
        .await
        .map_err(error_info)
}

/// Puts back the example (and its body) of delete `undo`.
#[tauri::command]
#[specta::specta]
pub async fn example_restore<R: Runtime>(
    window: WebviewWindow<R>,
    undo: UndoId,
) -> Result<ExampleSummary, ErrorInfo> {
    engine(&window)?
        .restore_example(undo)
        .await
        .map_err(error_info)
}

/// Shows example `id` as the response of view `view_id` (read like a tab's response).
#[tauri::command]
#[specta::specta]
pub async fn example_open<R: Runtime>(
    window: WebviewWindow<R>,
    view_id: String,
    id: Id,
) -> Result<ResponseView, ErrorInfo> {
    let engine = tab_engine(&window, &view_id)?;
    let view = engine
        .example_open(&view_id, id)
        .await
        .map_err(error_info)?;
    window
        .state::<AppState>()
        .own_view(window.label(), &view_id, &view);
    Ok(view)
}
