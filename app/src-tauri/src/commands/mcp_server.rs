//! MCP server commands: its status and activity, the answer of a window to a permission
//! question (`mcp-server://ask`), and the access token.

use sendrook_model::{ErrorInfo, McpActivity, McpServerStatus};
use tauri::{Runtime, State, WebviewWindow};

use crate::{AppState, error_info};

#[tauri::command]
#[specta::specta]
pub fn mcp_server_status(state: State<'_, AppState>) -> McpServerStatus {
    state.mcp_server.status()
}

#[tauri::command]
#[specta::specta]
pub fn mcp_server_activity(state: State<'_, AppState>) -> Vec<McpActivity> {
    state.mcp_server.activity()
}

/// Answers question `id` asked of the calling window; `mcp_server.not_found` when another
/// window was asked it or it is no longer open.
#[tauri::command]
#[specta::specta]
pub fn mcp_server_answer<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
    id: String,
    allow: bool,
) -> Result<(), ErrorInfo> {
    (state.mcp_asks.answer(window.label(), &id, allow)).map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn mcp_server_token(state: State<'_, AppState>) -> Result<String, ErrorInfo> {
    state.mcp_server.token().await.map_err(error_info)
}

/// Replaces the access token; clients holding the old one are rejected from now on.
#[tauri::command]
#[specta::specta]
pub async fn mcp_server_token_reset(state: State<'_, AppState>) -> Result<String, ErrorInfo> {
    state.mcp_server.reset_token().await.map_err(error_info)
}
