use sendrook_model::{ErrorInfo, ExampleSaved, ExampleSummary, Id, ResponseRef, ResponseView};
use tauri::State;

use crate::{AppState, check_tab, error_info};

/// Saves response `source` as an example of request `request_id`; sensitive headers
/// are dropped unless `keep_sensitive`.
#[tauri::command]
#[specta::specta]
pub async fn example_save(
    state: State<'_, AppState>,
    request_id: Id,
    source: ResponseRef,
    name: String,
    keep_sensitive: bool,
) -> Result<ExampleSaved, ErrorInfo> {
    let engine = &state.engine;
    engine
        .example_save(request_id, source, name, keep_sensitive)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_list(
    state: State<'_, AppState>,
    request_id: Id,
) -> Result<Vec<ExampleSummary>, ErrorInfo> {
    state
        .engine
        .example_list(request_id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_rename(
    state: State<'_, AppState>,
    id: Id,
    name: String,
) -> Result<ExampleSummary, ErrorInfo> {
    state
        .engine
        .example_rename(id, name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn example_delete(state: State<'_, AppState>, id: Id) -> Result<(), ErrorInfo> {
    state.engine.example_delete(id).await.map_err(error_info)
}

/// Shows example `id` as the response of view `view_id` (read like a tab's response).
#[tauri::command]
#[specta::specta]
pub async fn example_open(
    state: State<'_, AppState>,
    view_id: String,
    id: Id,
) -> Result<ResponseView, ErrorInfo> {
    check_tab(&view_id)?;
    let engine = &state.engine;
    engine.example_open(&view_id, id).await.map_err(error_info)
}
