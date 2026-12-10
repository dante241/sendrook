use std::path::Path;

use sendrook_model::{
    ErrorInfo, Id, WindowLocalState, WorkspaceSnapshot, WorkspaceTemplate, WorkspaceTree,
};
use tauri::{Runtime, State, WebviewWindow};

use crate::windows::{self, engine, engine_and_key};
use crate::{AppState, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn workspace_open<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<WorkspaceSnapshot, ErrorInfo> {
    windows::open_workspace(&window, &path).await
}

/// Creates the workspace folder `<name>` inside `parent` from `template`; `git` adds a
/// repository with a first commit, `gitignore` the general `.gitignore` entries.
#[tauri::command]
#[specta::specta]
pub async fn workspace_create<R: Runtime>(
    window: WebviewWindow<R>,
    parent: String,
    name: String,
    template: WorkspaceTemplate,
    git: bool,
    gitignore: bool,
) -> Result<WorkspaceSnapshot, ErrorInfo> {
    let options = sendrook_engine::CreateOptions { git, gitignore };
    windows::create_workspace(&window, &parent, &name, template, options).await
}

/// Whether the `git` command line is installed (New Workspace offers a repository then).
#[tauri::command]
#[specta::specta]
pub async fn git_available() -> Result<bool, ErrorInfo> {
    tauri::async_runtime::spawn_blocking(sendrook_engine::git_available)
        .await
        .map_err(internal)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_tree<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<WorkspaceTree, ErrorInfo> {
    engine(&window)?.tree().await.map_err(error_info)
}

/// Opens the root folder of the calling window's workspace in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn workspace_reveal<R: Runtime>(window: WebviewWindow<R>) -> Result<(), ErrorInfo> {
    let root = engine(&window)?.tree().await.map_err(error_info)?.root;
    tauri_plugin_opener::open_path(root, None::<&str>).map_err(internal)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_recent(state: State<'_, AppState>) -> Result<Vec<String>, ErrorInfo> {
    Ok(state.idle.user_settings().recent_workspaces)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_local_get<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<WindowLocalState, ErrorInfo> {
    let (engine, key) = engine_and_key(&window)?;
    engine.window_local(&key).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_local_set<R: Runtime>(
    window: WebviewWindow<R>,
    state: WindowLocalState,
) -> Result<(), ErrorInfo> {
    windows::set_local(&window, state).await
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_dirty<R: Runtime>(window: WebviewWindow<R>) -> Result<Vec<Id>, ErrorInfo> {
    Ok(engine(&window)?.dirty_requests().await)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_relative_path<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<String, ErrorInfo> {
    let engine = engine(&window)?;
    engine
        .workspace_relative_path(Path::new(&path))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn workspace_file_size<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<u64, ErrorInfo> {
    let engine = engine(&window)?;
    engine.file_size(Path::new(&path)).await.map_err(error_info)
}
