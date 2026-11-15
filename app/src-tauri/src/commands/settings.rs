use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, RequestSettings, SettingsExplain, SettingsTarget, UserSettings};
use tauri::{AppHandle, Runtime, State};

use crate::{AppState, apply_menu, error_info, internal};

/// Effective request settings of `target` with the level each value comes from.
#[tauri::command]
#[specta::specta]
pub async fn settings_explain(
    state: State<'_, AppState>,
    target: SettingsTarget,
) -> Result<SettingsExplain, ErrorInfo> {
    state
        .engine
        .settings_explain(target)
        .await
        .map_err(error_info)
}

/// Replaces the request settings stored at `target`'s level.
#[tauri::command]
#[specta::specta]
pub async fn settings_set_level(
    state: State<'_, AppState>,
    target: SettingsTarget,
    settings: RequestSettings,
) -> Result<SettingsExplain, ErrorInfo> {
    let engine = &state.engine;
    engine
        .set_settings(target, settings)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn settings_get(state: State<'_, AppState>) -> Result<UserSettings, ErrorInfo> {
    Ok(state.engine.user_settings())
}

/// Saves the user settings to `settings.json`, applies them, and rebuilds the menu
/// when the language changed.
#[tauri::command]
#[specta::specta]
pub async fn settings_set<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: UserSettings,
) -> Result<(), ErrorInfo> {
    Engine::save_user_settings(&state.settings_path, &settings).map_err(error_info)?;
    let relabel = settings.language != state.engine.user_settings().language;
    state.engine.set_user_settings(settings.clone());
    if relabel {
        apply_menu(&app, &settings).map_err(internal)?;
    }
    Ok(())
}
