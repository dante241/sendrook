use sendrook_model::{
    ErrorInfo, RequestSettings, SettingsExplain, SettingsSnapshot, SettingsTarget, UserSettings,
};
use tauri::{AppHandle, Runtime, State, WebviewWindow};

use crate::monitors::now_ms;
use crate::windows::{emit, engine};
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
/// `settings.stale_revision`), reschedules the monitors at once, sets the native window
/// theme, rebuilds the menu when the language changed and sends the new snapshot to
/// every window as `settings://changed`; a new colour theme also goes out as
/// `themes://changed`.
#[tauri::command]
#[specta::specta]
pub async fn settings_set<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: UserSettings,
    expected_revision: u64,
) -> Result<SettingsSnapshot, ErrorInfo> {
    let before = state.idle.user_settings();
    let snapshot = state
        .idle
        .set_user_settings_checked(settings, expected_revision)
        .map_err(error_info)?;
    let saved = &snapshot.settings;
    follow_settings(&state, saved).await;
    apply_shell(&app, &snapshot.settings, saved.language != before.language).map_err(internal)?;
    emit(&app, "settings://changed", &snapshot).map_err(internal)?;
    if saved.color_theme != before.color_theme {
        super::themes::themes_changed(&app, &state.idle).await?;
    }
    Ok(snapshot)
}

/// The monitors are rescheduled and the MCP server listener matched to `saved` at once;
/// a listener that fails shows in its status.
async fn follow_settings(state: &AppState, saved: &UserSettings) {
    state.monitors.reload(saved.monitors.clone(), now_ms());
    (state.mcp_server)
        .apply(&saved.mcp_server, state.mcp_port_override)
        .await;
}
