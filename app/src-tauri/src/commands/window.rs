//! Windows: open, bootstrap, tab transfer between windows, close. Window and transfer
//! failures surface as `window.*` codes; failures to create a window as `engine.internal`.

use sendrook_model::{
    ApiDesignOpen, ErrorInfo, Id, LoadTestOpen, RunTarget, TabTransfer, WindowBootstrap,
    WindowReceipt, WindowTarget,
};
use tauri::{Manager, Runtime, WebviewWindow};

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

/// Moves tab `tab_id` of the calling window to a new window; `draft` names the unsaved
/// request it shows (reopened from history), which the target receives with the tab.
#[tauri::command]
#[specta::specta]
pub async fn window_detach<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    draft: Option<windows::TabDraft>,
) -> Result<WindowReceipt, ErrorInfo> {
    windows::detach(&window, tab_id, draft).await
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

/// Opens the settings window on `section` (its first section when `None`); when it is
/// already open, focuses it and has it show `section`.
#[tauri::command]
#[specta::specta]
pub async fn window_open_settings<R: Runtime>(
    window: WebviewWindow<R>,
    section: Option<String>,
) -> Result<(), ErrorInfo> {
    windows::open_settings(window.app_handle(), section.as_deref())
}

/// Opens the workspaces window with `path` selected (the first workspace when `None`);
/// when it is already open, focuses it and has it select `path`.
#[tauri::command]
#[specta::specta]
pub async fn window_open_workspaces<R: Runtime>(
    window: WebviewWindow<R>,
    path: Option<String>,
) -> Result<(), ErrorInfo> {
    windows::open_workspaces(window.app_handle(), path.as_deref())
}

/// Runs UI command `command` in the main window used last (as a menu click would);
/// nothing without a main window.
#[tauri::command]
#[specta::specta]
pub async fn window_run_command<R: Runtime>(
    window: WebviewWindow<R>,
    command: String,
) -> Result<(), ErrorInfo> {
    windows::run_command(window.app_handle(), command).map_err(crate::internal)
}

/// Whether a main window is open (the settings and workspaces windows do not count).
#[tauri::command]
#[specta::specta]
pub async fn window_has_main<R: Runtime>(window: WebviewWindow<R>) -> Result<bool, ErrorInfo> {
    Ok(windows::has_main(window.app_handle()))
}

/// Opens the runner window of the calling window's workspace on `target` and returns
/// its label.
#[tauri::command]
#[specta::specta]
pub async fn window_open_runner<R: Runtime>(
    window: WebviewWindow<R>,
    target: RunTarget,
) -> Result<String, ErrorInfo> {
    windows::open_runner(&window, target)
}

/// Opens the LoadTest window of the caller's workspace on `open` (or shows `open` in
/// the one already open) and returns its label.
#[tauri::command]
#[specta::specta]
pub async fn window_open_load_test<R: Runtime>(
    window: WebviewWindow<R>,
    open: LoadTestOpen,
) -> Result<String, ErrorInfo> {
    windows::open_load_test(window.app_handle(), windows::engine(&window)?, open)
}

/// Opens the API Design window of the caller's workspace on `open` (or shows `open` in
/// the one already open) and returns its label.
#[tauri::command]
#[specta::specta]
pub async fn window_open_api_design<R: Runtime>(
    window: WebviewWindow<R>,
    open: ApiDesignOpen,
) -> Result<String, ErrorInfo> {
    windows::open_api_design(window.app_handle(), windows::engine(&window)?, open)
}

/// Opens the Git window of the caller's workspace (or focuses the one already open) and
/// returns its label.
#[tauri::command]
#[specta::specta]
pub async fn window_open_git<R: Runtime>(window: WebviewWindow<R>) -> Result<String, ErrorInfo> {
    windows::open_git(window.app_handle(), windows::engine(&window)?)
}

/// Opens the Extensions window on `item` (`plugins`, `plugin:<id>`, `themes`,
/// `templates`, `theme:<id>`, `template:<path>`) for the caller's workspace, or for
/// that of the main window used last when the caller is not a main window; an open one
/// is rebound and shows `item`.
#[tauri::command]
#[specta::specta]
pub async fn window_open_extensions<R: Runtime>(
    window: WebviewWindow<R>,
    item: Option<String>,
) -> Result<(), ErrorInfo> {
    windows::open_extensions(&window, item).await
}

/// Shows request `request_id` in a main window of the caller's workspace; `false` when
/// no main window shows that workspace.
#[tauri::command]
#[specta::specta]
pub async fn window_reveal_request<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
) -> Result<bool, ErrorInfo> {
    windows::reveal_request(&window, request_id)
}

/// Closes the calling window once the UI confirmed it.
#[tauri::command]
#[specta::specta]
pub async fn window_close<R: Runtime>(window: WebviewWindow<R>) -> Result<(), ErrorInfo> {
    windows::close(&window).await
}
