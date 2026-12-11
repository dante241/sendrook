//! Recent-workspace management by path (the workspaces window); every `path` is absolute,
//! as listed in `recent_workspaces`. Commands that change, move, trash or reveal a folder
//! take only a path of that list (`workspace.not_recent` otherwise), so a webview cannot
//! reach any other folder through them.

use std::path::Path;

use sendrook_engine::EngineError;
use sendrook_model::{
    ErrorInfo, FileChangePolicy, Id, RequestSettings, WorkspaceEntry, WorkspaceInfo,
};
use tauri::{AppHandle, Runtime, State};

use crate::{AppState, error_info, internal, windows};

/// `path` when it is one of the recent workspaces, else `workspace.not_recent`.
fn recent<'a>(state: &AppState, path: &'a str) -> Result<&'a Path, ErrorInfo> {
    let found = Path::new(path);
    let listed = state.idle.user_settings().recent_workspaces;
    if listed.iter().any(|p| Path::new(p) == found) {
        return Ok(found);
    }
    Err(error_info(EngineError::WorkspaceNotRecent {
        path: found.to_path_buf(),
    }))
}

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

/// Deletes the history entries of the workspace at `path`; how many there were.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_history_clear(
    state: State<'_, AppState>,
    path: String,
) -> Result<u64, ErrorInfo> {
    let path = recent(&state, &path)?;
    state.registry.history_clear(path).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspaces_rename(
    state: State<'_, AppState>,
    path: String,
    name: String,
) -> Result<WorkspaceInfo, ErrorInfo> {
    let path = recent(&state, &path)?;
    state.registry.rename(path, &name).await.map_err(error_info)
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
    let path = recent(&state, &path)?;
    state
        .registry
        .move_to(path, Path::new(&to))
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
    let path = recent(&state, &path)?;
    state
        .registry
        .set_default_env(path, env)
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
    let path = recent(&state, &path)?;
    state
        .registry
        .set_defaults(path, settings)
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
    let path = recent(&state, &path)?;
    state
        .registry
        .set_file_change(path, policy)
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
    let path = recent(&state, &path)?;
    state
        .registry
        .set_reload(path, reload)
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
    let path = recent(&state, &path)?;
    state
        .registry
        .relocate(path, Path::new(&to))
        .await
        .map_err(error_info)
}

/// Puts the folder of a workspace no window shows into the Trash and deletes its
/// secrets and cookie jar.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_trash(state: State<'_, AppState>, path: String) -> Result<(), ErrorInfo> {
    let path = recent(&state, &path)?;
    state.registry.trash(path).await.map_err(error_info)
}

/// Selects the folder `path` in the OS file manager; nothing is opened or run.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_reveal(state: State<'_, AppState>, path: String) -> Result<(), ErrorInfo> {
    let path = recent(&state, &path)?;
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(internal)
}

/// Focuses a window showing the workspace at `path`; with none, opens a new main window on it.
#[tauri::command]
#[specta::specta]
pub async fn workspaces_open<R: Runtime>(app: AppHandle<R>, path: String) -> Result<(), ErrorInfo> {
    windows::show_workspace(&app, &path).await
}
