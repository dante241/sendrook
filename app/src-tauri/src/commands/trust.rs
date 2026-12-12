//! Workspace trust: whether the scripts of the window's workspace may run.

use sendrook_model::{ErrorInfo, TrustDecision, WorkspaceTrust};
use tauri::{Runtime, State, WebviewWindow};

use crate::windows::engine;
use crate::{AppState, error_info};

/// Trust state, script census and origin of the window's workspace.
#[tauri::command]
#[specta::specta]
pub async fn workspace_trust_get<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<WorkspaceTrust, ErrorInfo> {
    engine(&window)?.workspace_trust().await.map_err(error_info)
}

/// Trusts, denies (this session only) or revokes the window's workspace.
#[tauri::command]
#[specta::specta]
pub async fn workspace_trust_set<R: Runtime>(
    window: WebviewWindow<R>,
    decision: TrustDecision,
) -> Result<WorkspaceTrust, ErrorInfo> {
    engine(&window)?
        .set_workspace_trust(decision)
        .await
        .map_err(error_info)
}

/// For each workspace root: whether it is trusted (compared canonically).
#[tauri::command]
#[specta::specta]
pub async fn workspace_trust_roots(
    state: State<'_, AppState>,
    roots: Vec<String>,
) -> Result<Vec<bool>, ErrorInfo> {
    Ok(state.idle.trusted_roots(&roots))
}
