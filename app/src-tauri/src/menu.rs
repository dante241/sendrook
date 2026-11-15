//! Application menu, labelled from `locales/<lang>/menu.ftl`. No predefined
//! "Close Window" item, so Cmd/Ctrl+W reaches the webview.

use std::collections::BTreeMap;

use sendrook_engine::i18n::Translator;
use sendrook_model::UserSettings;
use tauri::menu::{Menu, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, Runtime};

/// Title of the app submenu.
const PRODUCT_NAME: &str = "Sendrook";

/// Every label of the app menu, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuLabels {
    pub app: String,
    pub quit: String,
    pub edit: String,
    pub undo: String,
    pub redo: String,
    pub cut: String,
    pub copy: String,
    pub paste: String,
    pub select_all: String,
}

/// The menu labels in `lang`.
pub fn labels(lang: &str) -> MenuLabels {
    let tr = Translator::new(lang);
    let label = |id: &str| tr.message(id, &BTreeMap::new());
    MenuLabels {
        app: PRODUCT_NAME.to_owned(),
        quit: label("menu-app-quit"),
        edit: label("menu-edit"),
        undo: label("menu-edit-undo"),
        redo: label("menu-edit-redo"),
        cut: label("menu-edit-cut"),
        copy: label("menu-edit-copy"),
        paste: label("menu-edit-paste"),
        select_all: label("menu-edit-select-all"),
    }
}

/// Managed state that takes the place of installing a native menu: it receives the
/// labels the menu would be built from. For runtimes that cannot create menus on the
/// calling thread (`tauri::test` on macOS).
pub struct MenuOverride(pub Box<dyn Fn(MenuLabels) + Send + Sync>);

/// Menu language: the settings' language, else the system locale.
fn menu_lang(s: &UserSettings) -> String {
    s.language
        .clone()
        .or_else(sys_locale::get_locale)
        .unwrap_or_default()
}

/// Replaces the menu with one labelled in the settings' language.
pub(crate) fn apply<R: Runtime>(app: &AppHandle<R>, s: &UserSettings) -> tauri::Result<()> {
    let labels = labels(&menu_lang(s));
    match app.try_state::<MenuOverride>() {
        Some(over) => (over.0)(labels),
        None => {
            app.set_menu(build(app, &labels)?)?;
        }
    }
    Ok(())
}

fn build<R: Runtime>(app: &AppHandle<R>, l: &MenuLabels) -> tauri::Result<Menu<R>> {
    let app_menu = Submenu::with_items(
        app,
        &l.app,
        true,
        &[&PredefinedMenuItem::quit(app, Some(&l.quit))?],
    )?;
    let edit = Submenu::with_items(
        app,
        &l.edit,
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(&l.undo))?,
            &PredefinedMenuItem::redo(app, Some(&l.redo))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some(&l.cut))?,
            &PredefinedMenuItem::copy(app, Some(&l.copy))?,
            &PredefinedMenuItem::paste(app, Some(&l.paste))?,
            &PredefinedMenuItem::select_all(app, Some(&l.select_all))?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &edit])
}
