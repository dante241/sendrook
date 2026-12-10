//! Recent-workspace management by path (the workspaces window); every `path` is absolute,
//! as listed in `recent_workspaces`.

use std::path::Path;

use sendrook_model::{
    ErrorInfo, FileChangePolicy, Id, RequestSettings, WorkspaceEntry, WorkspaceInfo,
};
use tauri::{AppHandle, Runtime, State};

use crate::{AppState, error_info, internal, windows};

#[tauri::command]
#[specta::specta]
pub async fn workspaces_list(state: State<'_, AppState>) -> Result<Vec<WorkspaceEntry>, ErrorInfo> {
    Ok(state.registry.list())
}

#[tauri::command]
#[specta::specta]
pub async fn workspaces_info(
    state: State<'_, AppState>,
    path: String,
) -> Result<WorkspaceInfo, ErrorInfo> {
    state
        .registry
        .info(Path::new(&path))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspaces_rename(
    state: State<'_, AppState>,
    path: String,
    name: String,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .rename(Path::new(&path), &name)
        .await
        .map_err(error_info)
}

/// Moves the folder of a workspace to `to`, the full destination path; windows showing
/// it follow it there with their tabs.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_move(
    state: State<'_, AppState>,
    path: String,
    to: String,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .move_to(Path::new(&path), Path::new(&to))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspaces_set_default_env(
    state: State<'_, AppState>,
    path: String,
    env: Option<Id>,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .set_default_env(Path::new(&path), env)
        .await
        .map_err(error_info)
}

/// Sets the workspace-level request settings.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_set_defaults(
    state: State<'_, AppState>,
    path: String,
    settings: RequestSettings,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .set_defaults(Path::new(&path), settings)
        .await
        .map_err(error_info)
}

/// Sets (`null` clears) what this checkout does when an open request changes on disk.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_set_file_change(
    state: State<'_, AppState>,
    path: String,
    policy: Option<FileChangePolicy>,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .set_file_change(Path::new(&path), policy)
        .await
        .map_err(error_info)
}

/// Sets whether this checkout reloads open requests that change on disk.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_set_reload(
    state: State<'_, AppState>,
    path: String,
    reload: bool,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let registry = &state.registry;
    registry
        .set_reload(Path::new(&path), reload)
        .await
        .map_err(error_info)
}

/// Drops `path` from the recent workspaces; no file changes.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_forget(state: State<'_, AppState>, path: String) -> Result<(), ErrorInfo> {
    state.registry.forget(Path::new(&path)).map_err(error_info)
}

/// Replaces the recent entry `path` in place with `to`, which must hold a workspace.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_relocate(
    state: State<'_, AppState>,
    path: String,
    to: String,
) -> Result<WorkspaceEntry, ErrorInfo> {
    let registry = &state.registry;
    registry
        .relocate(Path::new(&path), Path::new(&to))
        .await
        .map_err(error_info)
}

/// Puts the folder of a workspace no window shows into the Trash and deletes its
/// secrets and cookie jar.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_trash(state: State<'_, AppState>, path: String) -> Result<(), ErrorInfo> {
    state
        .registry
        .trash(Path::new(&path))
        .await
        .map_err(error_info)
}

/// Opens the folder `path` in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_reveal(path: String) -> Result<(), ErrorInfo> {
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(internal)
}

/// Focuses a window showing the workspace at `path`; with none, opens a new main window on it.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_open<R: Runtime>(app: AppHandle<R>, path: String) -> Result<(), ErrorInfo> {
    windows::show_workspace(&app, &path).await
}
