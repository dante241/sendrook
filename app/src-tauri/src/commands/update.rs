//! Updater commands: check now, install the pending update with progress, and read the
//! pending update without asking the server.

use sendrook_model::ErrorInfo;
use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime};

use crate::update::{self, UpdateInfo, UpdateProgress};

/// Asks the release server now, whatever the switch, the daily mark or the skipped
/// version; `null` when the running app is the latest.
#[tauri::command]
#[specta::specta]
pub async fn update_check<R: Runtime>(app: AppHandle<R>) -> Result<Option<UpdateInfo>, ErrorInfo> {
    update::check(&app).await
}

/// Downloads, verifies and installs the pending update, then restarts the app.
#[tauri::command]
#[specta::specta]
pub async fn update_install<R: Runtime>(
    app: AppHandle<R>,
    on_progress: Channel<UpdateProgress>,
) -> Result<(), ErrorInfo> {
    update::install(&app, on_progress).await
}

/// The update found by the last check (manual or at launch), if any.
#[tauri::command]
#[specta::specta]
pub fn update_pending<R: Runtime>(app: AppHandle<R>) -> Option<UpdateInfo> {
    update::pending(&app)
}
