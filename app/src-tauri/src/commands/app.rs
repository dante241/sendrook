use sendrook_model::ErrorInfo;
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use crate::{AppState, internal, startup};

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AppInfo {
    pub version: String,
    pub system_locale: Option<String>,
    pub settings_path: String,
    pub data_dir: String,
    /// Milliseconds from process start to the first window shown.
    pub startup_ms: u64,
    /// Why `settings.json` could not be loaded at startup; defaults are in use and the
    /// file is kept until the user changes a setting.
    pub settings_error: Option<ErrorInfo>,
}

#[tauri::command]
#[specta::specta]
pub async fn app_info<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<AppInfo, ErrorInfo> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        system_locale: sys_locale::get_locale(),
        settings_path: state.settings_path.to_string_lossy().into_owned(),
        data_dir: state.data_dir().to_string_lossy().into_owned(),
        startup_ms: startup::startup_ms(),
        settings_error: state.settings_write().clone(),
    })
}

/// Shows the app data directory (where `settings.json` lives) in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn app_reveal_data_dir(state: State<'_, AppState>) -> Result<(), ErrorInfo> {
    tauri_plugin_opener::reveal_item_in_dir(state.data_dir()).map_err(internal)
}
