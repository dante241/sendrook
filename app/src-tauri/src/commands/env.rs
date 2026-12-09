use sendrook_model::{
    EnvDeleteReceipt, Environment, EnvironmentSnapshot, ErrorInfo, Id, UndoId, Variable,
    VariableContext,
};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

#[tauri::command]
#[specta::specta]
pub async fn env_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?.environments().await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn env_select<R: Runtime>(
    window: WebviewWindow<R>,
    id: Option<Id>,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?
        .select_environment(id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn env_create<R: Runtime>(
    window: WebviewWindow<R>,
    name: String,
    expected_revision: u64,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?
        .create_environment(name, expected_revision)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn env_save<R: Runtime>(
    window: WebviewWindow<R>,
    environment: Environment,
    expected_revision: u64,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?
        .save_environment(environment, expected_revision)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn env_delete<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    expected_revision: u64,
) -> Result<EnvDeleteReceipt, ErrorInfo> {
    engine(&window)?
        .delete_environment(id, expected_revision)
        .await
        .map_err(error_info)
}

/// Puts back the environment of delete `undo`, active again if it was.
#[tauri::command]
#[specta::specta]
pub async fn env_restore<R: Runtime>(
    window: WebviewWindow<R>,
    undo: UndoId,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?
        .restore_environment(undo)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn globals_set<R: Runtime>(
    window: WebviewWindow<R>,
    variables: Vec<Variable>,
    expected_revision: u64,
) -> Result<EnvironmentSnapshot, ErrorInfo> {
    engine(&window)?
        .set_globals(variables, expected_revision)
        .await
        .map_err(error_info)
}

/// What the editor needs to highlight and complete the templates of a request.
#[tauri::command]
#[specta::specta]
pub async fn vars_context<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
) -> Result<VariableContext, ErrorInfo> {
    engine(&window)?
        .variable_context(request_id)
        .await
        .map_err(error_info)
}
