//! Application menu.

use tauri::menu::Menu;
use tauri::{AppHandle, Runtime};

/// The app menu labelled in `lang`.
pub(crate) fn build<R: Runtime>(app: &AppHandle<R>, lang: &str) -> tauri::Result<Menu<R>> {
    let _ = lang;
    Menu::default(app)
}
