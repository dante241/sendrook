use sendrook_model::{
    ErrorInfo, RequestSettings, SettingsExplain, SettingsSnapshot, SettingsTarget, UserSettings,
};
use tauri::{AppHandle, Emitter, Runtime, State, WebviewWindow};

use crate::windows::engine;
use crate::{AppState, apply_shell, error_info, internal};

/// Effective request settings of `target` with the level each value comes from.
#[tauri::command]
#[specta::specta]
pub async fn settings_explain<R: Runtime>(
    window: WebviewWindow<R>,
    target: SettingsTarget,
) -> Result<SettingsExplain, ErrorInfo> {
    engine(&window)?
        .settings_explain(target)
        .await
        .map_err(error_info)
}

/// Replaces the request settings stored at `target`'s level.
#[tauri::command]
#[specta::specta]
pub async fn settings_set_level<R: Runtime>(
    window: WebviewWindow<R>,
    target: SettingsTarget,
    settings: RequestSettings,
) -> Result<SettingsExplain, ErrorInfo> {
    engine(&window)?
        .set_settings(target, settings)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_get(state: State<'_, AppState>) -> Result<SettingsSnapshot, ErrorInfo> {
    Ok(state.idle.user_settings_snapshot())
}

/// Saves the user settings when `expected_revision` is still current (else
/// `settings.stale_revision`), sets the native window theme, rebuilds the menu when the
/// language changed and sends the new snapshot to every window as `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn settings_set<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: UserSettings,
    expected_revision: u64,
) -> Result<SettingsSnapshot, ErrorInfo> {
    let language = state.idle.user_settings().language;
    let snapshot = state
        .idle
        .set_user_settings_checked(settings, expected_revision)
        .map_err(error_info)?;
    // The scheduler takes the new monitor list at once.
    let monitors = snapshot.settings.monitors.clone();
    state.monitors.reload(monitors, crate::monitors::now_ms());
    let relabel = snapshot.settings.language != language;
    apply_shell(&app, &snapshot.settings, relabel).map_err(internal)?;
    app.emit("settings://changed", &snapshot)
        .map_err(internal)?;
    Ok(snapshot)
}
