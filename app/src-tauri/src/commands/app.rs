use std::path::PathBuf;

use sendrook_engine::EngineError;
use sendrook_model::{ActiveTheme, DataDirNotice, Diagnostic, ErrorInfo, PendingDataDir};
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use crate::appearance::{Appearance, SystemAppearance};
use crate::{AppState, error_info, internal, startup};

/// The OS the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

impl Platform {
    /// The running OS; other Unix desktops count as Linux.
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Macos
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AppInfo {
    pub version: String,
    pub system_locale: Option<String>,
    pub settings_path: String,
    /// The data folder in effect (history, cookie jars).
    pub data_dir: String,
    /// Problems with the configured data folder found at start-up.
    pub data_dir_warnings: Vec<Diagnostic>,
    /// Why the history store could not open; sends are not recorded then.
    pub history_error: Option<ErrorInfo>,
    /// Milliseconds from process start to the first `app_info` call (the UI makes it
    /// while booting, before the window is shown).
    pub startup_ms: u64,
    /// Why `settings.json` could not be loaded at startup; defaults are in use and the
    /// file is kept until the user changes a setting.
    pub settings_error: Option<ErrorInfo>,
    pub platform: Platform,
    /// System accent and focus ring colors: only on macOS, `null` when unreadable.
    pub appearance: Option<Appearance>,
    /// The colour theme in use.
    pub color_theme: ActiveTheme,
}

#[tauri::command]
#[specta::specta]
pub async fn app_info<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    system: State<'_, SystemAppearance>,
) -> Result<AppInfo, ErrorInfo> {
    let shared = state.idle.shared();
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        system_locale: sys_locale::get_locale(),
        settings_path: state.settings_path.to_string_lossy().into_owned(),
        data_dir: state.data_dir().to_string_lossy().into_owned(),
        data_dir_warnings: shared.data_dir_warnings(),
        history_error: shared.history_error().map(error_info),
        startup_ms: startup::startup_ms(),
        settings_error: shared.settings_error().map(error_info),
        platform: Platform::current(),
        appearance: system.current(),
        color_theme: state.idle.active_theme(),
    })
}

/// Shows the data folder in effect in the OS file manager.
#[tauri::command]
#[specta::specta]
pub async fn app_reveal_data_dir(state: State<'_, AppState>) -> Result<(), ErrorInfo> {
    tauri_plugin_opener::reveal_item_in_dir(state.data_dir()).map_err(internal)
}

/// Records `path` (`None` = the default folder) as the data folder to move to at the
/// next start; nothing moves now.
#[tauri::command]
#[specta::specta]
pub async fn app_data_dir_set(
    state: State<'_, AppState>,
    path: Option<String>,
    expected_revision: u64,
) -> Result<PendingDataDir, ErrorInfo> {
    state
        .registry
        .set_data_dir(path.map(PathBuf::from), expected_revision)
        .await
        .map_err(error_info)
}

/// What happened to the data folder at start-up; once, then `null`.
#[tauri::command]
#[specta::specta]
pub async fn app_data_dir_notice(
    state: State<'_, AppState>,
) -> Result<Option<DataDirNotice>, ErrorInfo> {
    Ok(state.idle.shared().take_data_dir_notice())
}

/// Restarts the app (a pending data folder move runs at the next start).
#[tauri::command]
#[specta::specta]
pub async fn app_restart<R: Runtime>(app: AppHandle<R>) -> Result<(), ErrorInfo> {
    crate::on_exit(&app);
    app.restart()
}

/// Opens an `http`/`https` link in the default browser; anything else is `app.invalid_link`.
#[tauri::command]
#[specta::specta]
pub async fn app_open_link(url: String) -> Result<(), ErrorInfo> {
    open_link(&url)
}

/// Opens `url` in the default browser if it is an `http`/`https` link; anything else
/// is `app.invalid_link` and nothing is opened.
pub(crate) fn open_link(url: &str) -> Result<(), ErrorInfo> {
    let parsed = http_link(url)?;
    tauri_plugin_opener::open_url(parsed.as_str(), None::<&str>).map_err(internal)
}

fn http_link(url: &str) -> Result<tauri::Url, ErrorInfo> {
    let parsed = tauri::Url::parse(url).map_err(|_| error_info(EngineError::InvalidLink))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(error_info(EngineError::InvalidLink));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::http_link;

    #[test]
    fn only_http_and_https_links_pass() {
        for url in [
            "file:///etc/passwd",
            "smb://x",
            "myapp://x",
            "javascript:alert(1)",
            "not a url",
        ] {
            let e = http_link(url).unwrap_err();
            assert_eq!(e.code, "app.invalid_link", "{url}");
        }
        for url in [
            "https://idp.example/authorize?x=1",
            "http://127.0.0.1:8080/device",
        ] {
            assert!(http_link(url).is_ok(), "{url}");
        }
    }
}
