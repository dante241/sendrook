use std::path::Path;

use sendrook_model::{CookieRow, CookieSnapshot, ErrorInfo};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

#[tauri::command]
#[specta::specta]
pub async fn cookie_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<CookieSnapshot, ErrorInfo> {
    engine(&window)?.cookies_list().await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn cookie_set<R: Runtime>(
    window: WebviewWindow<R>,
    row: CookieRow,
    expected_revision: u64,
) -> Result<CookieSnapshot, ErrorInfo> {
    engine(&window)?
        .cookie_set(row, expected_revision)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn cookie_delete<R: Runtime>(
    window: WebviewWindow<R>,
    domain: String,
    path: String,
    name: String,
    expected_revision: u64,
) -> Result<CookieSnapshot, ErrorInfo> {
    engine(&window)?
        .cookie_delete(domain, path, name, expected_revision)
        .await
        .map_err(error_info)
}

/// Removes the cookies of `domain`, or all of them when `None`.
#[tauri::command]
#[specta::specta]
pub async fn cookie_clear<R: Runtime>(
    window: WebviewWindow<R>,
    domain: Option<String>,
    expected_revision: u64,
) -> Result<CookieSnapshot, ErrorInfo> {
    engine(&window)?
        .cookies_clear(domain, expected_revision)
        .await
        .map_err(error_info)
}

/// Adds the cookies of the JSON file `path` (an array of `CookieRow`), replacing those
/// with the same domain, path and name; returns how many the file holds.
#[tauri::command]
#[specta::specta]
pub async fn cookies_import<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<u32, ErrorInfo> {
    engine(&window)?
        .cookies_import(Path::new(&path))
        .await
        .map_err(error_info)
}

/// Writes every cookie of the jar to the JSON file `path` (an array of `CookieRow`).
#[tauri::command]
#[specta::specta]
pub async fn cookies_export<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .cookies_export(Path::new(&path))
        .await
        .map_err(error_info)
}
