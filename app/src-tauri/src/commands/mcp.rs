//! Tools, resources and prompts of the MCP session open in a tab.

use sendrook_engine::CancellationToken;
use sendrook_model::{ErrorInfo, McpCall, McpCallKind, McpCallResult, McpEntry, SendContext};
use tauri::{Manager, Runtime, WebviewWindow};

use crate::windows::engine;
use crate::{AppState, check_tab, error_info};

/// The entries of `kind` of the MCP session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn mcp_list<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    kind: McpCallKind,
) -> Result<Vec<McpEntry>, ErrorInfo> {
    check_tab(&tab_id)?;
    window
        .state::<AppState>()
        .check_owner(window.label(), &tab_id)?;
    (engine(&window)?.mcp_list(&tab_id, kind).await).map_err(error_info)
}

/// Runs `call` on the MCP session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn mcp_call<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    call: McpCall,
) -> Result<McpCallResult, ErrorInfo> {
    check_tab(&tab_id)?;
    window
        .state::<AppState>()
        .check_owner(window.label(), &tab_id)?;
    let ctx = SendContext::default();
    let engine = engine(&window)?;
    (engine
        .mcp_call(&tab_id, call, &ctx, CancellationToken::new())
        .await)
        .map_err(error_info)
}
