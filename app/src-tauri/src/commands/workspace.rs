use std::path::Path;

use sendrook_model::{
    ErrorInfo, Id, LocalState, WorkspaceSnapshot, WorkspaceTemplate, WorkspaceTree,
};
use tauri::State;

use crate::{AppState, error_info, startup};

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
    startup::record_recent(&state, &path)?;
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
    startup::record_recent(&state, &path)?;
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
pub async fn workspace_local_get(state: State<'_, AppState>) -> Result<LocalState, ErrorInfo> {
    state.engine.local_state().await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_local_set(
    state: State<'_, AppState>,
    local: LocalState,
) -> Result<(), ErrorInfo> {
    state
        .engine
        .set_local_state(local)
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
