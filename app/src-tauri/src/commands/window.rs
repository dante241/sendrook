//! Windows: open, bootstrap, tab transfer between windows, close. Window and transfer
//! failures surface as `window.*` codes; failures to create a window as `engine.internal`.

use sendrook_model::{ErrorInfo, Id, TabTransfer, WindowBootstrap, WindowReceipt, WindowTarget};

use crate::internal;

/// Opens a new window on `target`; async because creating a window from a sync command
/// deadlocks on Windows.
#[tauri::command]
#[specta::specta]
pub async fn window_open(target: WindowTarget) -> Result<WindowReceipt, ErrorInfo> {
    let _ = target;
    Err(internal("not implemented"))
}

/// Everything the calling window needs to render its first frame.
#[tauri::command]
#[specta::specta]
pub async fn window_bootstrap() -> Result<WindowBootstrap, ErrorInfo> {
    Err(internal("not implemented"))
}

/// Moves tab `tab_id` of the calling window to a new window.
#[tauri::command]
#[specta::specta]
pub async fn window_detach(tab_id: String) -> Result<WindowReceipt, ErrorInfo> {
    let _ = tab_id;
    Err(internal("not implemented"))
}

/// The calling window is ready; returns the tab transferred to it, if any.
#[tauri::command]
#[specta::specta]
pub async fn window_ready(transfer_id: Option<Id>) -> Result<Option<TabTransfer>, ErrorInfo> {
    let _ = transfer_id;
    Err(internal("not implemented"))
}

/// Closes the calling window once the UI confirmed it.
#[tauri::command]
#[specta::specta]
pub async fn window_close() -> Result<(), ErrorInfo> {
    Err(internal("not implemented"))
}
