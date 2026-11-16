use std::path::Path;

use sendrook_model::{
    ErrorInfo, Id, WindowLocalState, WorkspaceSnapshot, WorkspaceTemplate, WorkspaceTree,
};
use tauri::State;

use crate::{AppState, error_info};

/// Key of the main window's entry in `local.yaml`.
const MAIN_WINDOW: &str = "main";

#[tauri::command]
#[specta::specta]
pub async fn workspace_open(
    state: State<'_, AppState>,
    path: String,
) -> Result<WorkspaceSnapshot, ErrorInfo> {
    let snapshot = state
        .engine
        .open_workspace(Path::new(&path))
        .await
        .map_err(error_info)?;
    state.engine.add_recent(&path).map_err(error_info)?;
    Ok(snapshot)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_create(
    state: State<'_, AppState>,
    path: String,
    name: String,
    template: WorkspaceTemplate,
) -> Result<WorkspaceSnapshot, ErrorInfo> {
    let engine = &state.engine;
    let snapshot = engine
        .create_workspace(Path::new(&path), &name, template)
        .await
        .map_err(error_info)?;
    engine.add_recent(&path).map_err(error_info)?;
    Ok(snapshot)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_tree(state: State<'_, AppState>) -> Result<WorkspaceTree, ErrorInfo> {
    state.engine.tree().await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_recent(state: State<'_, AppState>) -> Result<Vec<String>, ErrorInfo> {
    Ok(state.engine.user_settings().recent_workspaces)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_local_get(
    state: State<'_, AppState>,
) -> Result<WindowLocalState, ErrorInfo> {
    let engine = &state.engine;
    engine.window_local(MAIN_WINDOW).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_local_set(
    app_state: State<'_, AppState>,
    state: WindowLocalState,
) -> Result<(), ErrorInfo> {
    let engine = &app_state.engine;
    engine
        .set_window_local(MAIN_WINDOW, state)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_dirty(state: State<'_, AppState>) -> Result<Vec<Id>, ErrorInfo> {
    Ok(state.engine.dirty_requests().await)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_relative_path(
    state: State<'_, AppState>,
    path: String,
) -> Result<String, ErrorInfo> {
    state
        .engine
        .workspace_relative_path(Path::new(&path))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_file_size(
    state: State<'_, AppState>,
    path: String,
) -> Result<u64, ErrorInfo> {
    state
        .engine
        .file_size(Path::new(&path))
        .await
        .map_err(error_info)
}
