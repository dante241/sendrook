//! Workspace trust: whether the scripts of a workspace may run. Without `path` the
//! commands act on the calling window's workspace; the workspaces window passes the
//! `path` of an open workspace (one a window has open, else `engine.no_workspace`).

use std::path::Path;
use std::sync::Arc;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{ErrorInfo, TrustDecision, WorkspaceTrust};
use tauri::{AppHandle, Runtime, State, WebviewWindow};

use crate::windows::{emit, engine};
use crate::{AppState, error_info, internal};

/// The engine of the open workspace at `path`, else of the calling window.
async fn trust_engine<R: Runtime>(
    window: &WebviewWindow<R>,
    state: &AppState,
    path: Option<String>,
) -> Result<Arc<Engine>, ErrorInfo> {
    let Some(path) = path else {
        return engine(window);
    };
    let path = Path::new(&path);
    if !state.registry.is_live(path) {
        return Err(error_info(EngineError::NoWorkspace));
    }
    let (engine, _) = state.registry.open(path).await.map_err(error_info)?;
    Ok(engine)
}

/// Trust state, script census and origin of the workspace at `path` (else the window's).
#[tauri::command]
#[specta::specta]
pub async fn workspace_trust_get<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<WorkspaceTrust, ErrorInfo> {
    trust_engine(&window, &state, path)
        .await?
        .workspace_trust()
        .await
        .map_err(error_info)
}

/// Trusts, denies (this session only) or revokes the workspace at `path` (else the
/// window's); the trusted roots live in the user settings, so every window gets the new
/// snapshot as `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn workspace_trust_set<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
    decision: TrustDecision,
    path: Option<String>,
) -> Result<WorkspaceTrust, ErrorInfo> {
    let trust = trust_engine(&window, &state, path)
        .await?
        .set_workspace_trust(decision)
        .await
        .map_err(error_info)?;
    emit(
        &app,
        "settings://changed",
        state.idle.user_settings_snapshot(),
    )
    .map_err(internal)?;
    Ok(trust)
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
