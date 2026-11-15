//! Application menu, labelled from `locales/<lang>/menu.ftl`. No predefined
//! "Close Window" item, so Cmd/Ctrl+W reaches the webview.

use std::collections::BTreeMap;

use sendrook_engine::i18n::Translator;
use tauri::menu::{Menu, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Runtime};

/// The app menu labelled in `lang`.
pub(crate) fn build<R: Runtime>(app: &AppHandle<R>, lang: &str) -> tauri::Result<Menu<R>> {
    let tr = Translator::new(lang);
    let label = |id: &str| tr.message(id, &BTreeMap::new());
    let app_menu = Submenu::with_items(
        app,
        &app.package_info().name,
        true,
        &[&PredefinedMenuItem::quit(
            app,
            Some(&label("menu-app-quit")),
        )?],
    )?;
    let edit = Submenu::with_items(
        app,
        label("menu-edit"),
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(&label("menu-edit-undo")))?,
            &PredefinedMenuItem::redo(app, Some(&label("menu-edit-redo")))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some(&label("menu-edit-cut")))?,
            &PredefinedMenuItem::copy(app, Some(&label("menu-edit-copy")))?,
            &PredefinedMenuItem::paste(app, Some(&label("menu-edit-paste")))?,
            &PredefinedMenuItem::select_all(app, Some(&label("menu-edit-select-all")))?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &edit])
}
