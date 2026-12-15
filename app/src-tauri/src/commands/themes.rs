//! Colour themes: the installed list, preview, install, remove and export. Every change
//! of the installed themes or of the theme in use reaches every window as
//! `themes://changed` (`ThemeCatalog`), after the native window theme follows it.

use std::path::PathBuf;

use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, ThemeCatalog, ThemeInfo, ThemePreview, ThemeRemoved};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::windows::{emit, engine};
use crate::{AppState, apply_shell, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn theme_list<R: Runtime>(window: WebviewWindow<R>) -> Result<ThemeCatalog, ErrorInfo> {
    engine(&window)?.themes().await.map_err(error_info)
}

/// The theme file at `path`, read without installing it.
#[tauri::command]
#[specta::specta]
pub async fn theme_preview<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<ThemePreview, ErrorInfo> {
    engine(&window)?
        .theme_preview(PathBuf::from(path))
        .await
        .map_err(error_info)
}

/// Installs the theme file at `path` (`replace` overwrites the installed theme of the
/// same name).
#[tauri::command]
#[specta::specta]
pub async fn theme_install<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    replace: bool,
) -> Result<ThemeInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let info = (engine.theme_install(PathBuf::from(path), replace).await).map_err(error_info)?;
    themes_changed(window.app_handle(), &engine).await?;
    Ok(info)
}

/// Removes installed theme `id`; when it was in use, the settings that fall back to the
/// default theme also go out as `settings://changed`.
#[tauri::command]
#[specta::specta]
pub async fn theme_remove<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<ThemeRemoved, ErrorInfo> {
    let (app, engine) = (window.app_handle(), engine(&window)?);
    let removed = engine.theme_remove(&id).await.map_err(error_info)?;
    if let Some(snapshot) = &removed.settings {
        emit(app, "settings://changed", snapshot).map_err(internal)?;
    }
    themes_changed(app, &engine).await?;
    Ok(removed)
}

/// Writes theme `id` to `path`.
#[tauri::command]
#[specta::specta]
pub async fn theme_export<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    path: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .theme_export(&id, PathBuf::from(path))
        .await
        .map_err(error_info)
}

/// Sets the native window theme from the theme in use (its variant may have changed
/// with the settings unchanged) and sends the installed themes to every window as
/// `themes://changed`.
pub(crate) async fn themes_changed<R: Runtime>(
    app: &AppHandle<R>,
    engine: &Engine,
) -> Result<(), ErrorInfo> {
    let settings = app.state::<AppState>().idle.user_settings();
    apply_shell(app, &settings, false).map_err(internal)?;
    let catalog = engine.themes().await.map_err(error_info)?;
    emit(app, "themes://changed", catalog).map_err(internal)
}
