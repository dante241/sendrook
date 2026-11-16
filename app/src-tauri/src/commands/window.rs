//! Windows: open, bootstrap, tab transfer between windows, close. Window and transfer
//! failures surface as `window.*` codes; failures to create a window as `engine.internal`.

use sendrook_model::{ErrorInfo, Id, TabTransfer, WindowBootstrap, WindowReceipt, WindowTarget};
use tauri::{Runtime, WebviewWindow};

use crate::windows;

/// Opens a new window on `target`; async because creating a window from a sync command
/// deadlocks on Windows.
#[tauri::command]
#[specta::specta]
pub async fn window_open<R: Runtime>(
    window: WebviewWindow<R>,
    target: WindowTarget,
) -> Result<WindowReceipt, ErrorInfo> {
    windows::open(&window, target).await
}

/// Everything the calling window needs to render its first frame.
#[tauri::command]
#[specta::specta]
pub async fn window_bootstrap<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<WindowBootstrap, ErrorInfo> {
    windows::bootstrap(&window).await
}

/// Moves tab `tab_id` of the calling window to a new window.
#[tauri::command]
#[specta::specta]
pub async fn window_detach<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<WindowReceipt, ErrorInfo> {
    windows::detach(&window, tab_id).await
}

/// The calling window is ready; returns the tab transferred to it, if any.
#[tauri::command]
#[specta::specta]
pub async fn window_ready<R: Runtime>(
    window: WebviewWindow<R>,
    transfer_id: Option<Id>,
) -> Result<Option<TabTransfer>, ErrorInfo> {
    windows::ready(&window, transfer_id)
}

/// Closes the calling window once the UI confirmed it.
#[tauri::command]
#[specta::specta]
pub async fn window_close<R: Runtime>(window: WebviewWindow<R>) -> Result<(), ErrorInfo> {
    windows::close(&window).await
}
