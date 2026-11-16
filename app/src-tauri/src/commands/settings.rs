use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, RequestSettings, SettingsExplain, SettingsTarget, UserSettings};
use tauri::{AppHandle, Runtime, State};

use crate::{AppState, appearance, error_info, internal, menu};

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

/// Saves the user settings to `settings.json`, applies them, sets the native window
/// theme, and rebuilds the menu when the language changed. `recent_workspaces` is the
/// engine's own list: the app records it when a workspace opens, so a copy read earlier
/// never drops an entry.
#[tauri::command]
#[specta::specta]
pub async fn settings_set<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: UserSettings,
) -> Result<(), ErrorInfo> {
    let mut load_error = state.settings_write();
    let current = state.engine.user_settings();
    let settings = UserSettings {
        recent_workspaces: current.recent_workspaces,
        ..settings
    };
    Engine::save_user_settings(&state.settings_path, &settings).map_err(error_info)?;
    *load_error = None;
    state.engine.set_user_settings(settings.clone());
    drop(load_error);
    appearance::apply_native_theme(&app, &settings.theme);
    if settings.language != current.language {
        menu::apply(&app, &settings).map_err(internal)?;
    }
    Ok(())
}
