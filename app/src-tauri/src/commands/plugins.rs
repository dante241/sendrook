//! WASM plugins: the installed list, preview, install, approval, enabling, grants and
//! removal. Every change reaches every window as `plugins://changed` (`PluginCatalog`);
//! a change of the themes a plugin registers also goes out as `themes://changed`, and
//! the settings that drop a removed plugin's theme as `settings://changed`.

use std::path::PathBuf;

use sendrook_engine::Engine;
use sendrook_model::{
    ErrorInfo, PluginCatalog, PluginGrants, PluginInfo, PluginPreview, PluginRemoved, PluginStatus,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use super::themes::themes_changed;
use crate::windows::{emit, engine};
use crate::{error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn plugin_list<R: Runtime>(window: WebviewWindow<R>) -> Result<PluginCatalog, ErrorInfo> {
    engine(&window)?.plugins().await.map_err(error_info)
}

/// The plugin file or folder at `path`, checked without installing it.
#[tauri::command]
#[specta::specta]
pub async fn plugin_preview<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<PluginPreview, ErrorInfo> {
    engine(&window)?
        .plugin_preview(PathBuf::from(path))
        .await
        .map_err(error_info)
}

/// Installs the plugin at `path` (`replace` overwrites the installed one of the same id,
/// which stays enabled when it asks for no more).
#[tauri::command]
#[specta::specta]
pub async fn plugin_install<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    replace: bool,
) -> Result<PluginInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let before = engine.plugins().await.map_err(error_info)?;
    let info = (engine.plugin_install(PathBuf::from(path), replace).await).map_err(error_info)?;
    let id = &info.installed.id;
    let themes = shows_themes(&info) || shows_themes_of(&before, id);
    plugins_changed(window.app_handle(), &engine, themes).await?;
    Ok(info)
}

/// Enables plugin `id` with `grants`.
#[tauri::command]
#[specta::specta]
pub async fn plugin_approve<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    grants: PluginGrants,
) -> Result<PluginInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let info = engine
        .plugin_approve(&id, grants)
        .await
        .map_err(error_info)?;
    plugins_changed(window.app_handle(), &engine, !info.theme_ids.is_empty()).await?;
    Ok(info)
}

/// Enables or disables plugin `id`, its grants kept.
#[tauri::command]
#[specta::specta]
pub async fn plugin_set_enabled<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    enabled: bool,
) -> Result<PluginInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let info = (engine.plugin_set_enabled(&id, enabled).await).map_err(error_info)?;
    plugins_changed(window.app_handle(), &engine, !info.theme_ids.is_empty()).await?;
    Ok(info)
}

/// Changes the grants of plugin `id`.
#[tauri::command]
#[specta::specta]
pub async fn plugin_set_grants<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
    grants: PluginGrants,
) -> Result<PluginInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let info = (engine.plugin_set_grants(&id, grants).await).map_err(error_info)?;
    plugins_changed(window.app_handle(), &engine, false).await?;
    Ok(info)
}

/// Moves plugin `id` to the trash and forgets it.
#[tauri::command]
#[specta::specta]
pub async fn plugin_remove<R: Runtime>(
    window: WebviewWindow<R>,
    id: String,
) -> Result<PluginRemoved, ErrorInfo> {
    let (app, engine) = (window.app_handle(), engine(&window)?);
    let catalog = engine.plugins().await.map_err(error_info)?;
    let themes = shows_themes_of(&catalog, &id);
    let removed = engine.plugin_remove(&id).await.map_err(error_info)?;
    if let Some(snapshot) = &removed.settings {
        emit(app, "settings://changed", snapshot).map_err(internal)?;
    }
    plugins_changed(app, &engine, themes).await?;
    Ok(removed)
}

/// Whether plugin `info` is enabled with themes, which the theme catalog then lists.
fn shows_themes(info: &PluginInfo) -> bool {
    info.installed.status == PluginStatus::Enabled && !info.theme_ids.is_empty()
}

/// Whether plugin `id` of `catalog` is enabled with themes.
fn shows_themes_of(catalog: &PluginCatalog, id: &str) -> bool {
    (catalog.plugins.iter()).any(|p| p.installed.id == id && shows_themes(p))
}

/// Sends the themes when the plugin themes changed (`themes`), then the plugins, to
/// every window.
async fn plugins_changed<R: Runtime>(
    app: &AppHandle<R>,
    engine: &Engine,
    themes: bool,
) -> Result<(), ErrorInfo> {
    if themes {
        themes_changed(app, engine).await?;
    }
    let catalog = engine.plugins().await.map_err(error_info)?;
    emit(app, "plugins://changed", catalog).map_err(internal)
}
