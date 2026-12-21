//! Application menu bar, labelled from `locales/<lang>/menu.ftl`. The app's own items
//! carry the UI command id: a click is sent to the focused window as `menu://command`,
//! which runs it like a shortcut would; `update-check` always goes to the `main` window,
//! which alone hosts the update sheet. Their accelerators are the effective shortcuts
//! the UI sends through `menu_set_bindings`. No predefined "Close Window" item, so
//! Cmd/Ctrl+W reaches the webview.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use sendrook_engine::i18n::Translator;
use sendrook_model::{MenuBinding, UserSettings};
use tauri::menu::{
    HELP_SUBMENU_ID, IsMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Manager, Runtime};

use crate::AppState;

/// Title of the app submenu.
const PRODUCT_NAME: &str = "Sendrook";

/// Event a clicked app item is sent as, to the focused window.
pub const MENU_COMMAND_EVENT: &str = "menu://command";

/// Payload of `menu://command`: the UI command id of the clicked item.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct MenuCommand {
    pub command: String,
}

/// Items the OS implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeItem {
    About,
    Quit,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Zoom,
}

/// One entry of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    /// An app item: `id` is the UI command it runs.
    Command {
        id: String,
        label: String,
        accelerator: Option<String>,
    },
    Native {
        item: NativeItem,
        label: String,
    },
    Separator,
}

/// One menu of the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuSpec {
    pub title: String,
    pub items: Vec<MenuEntry>,
}

/// Everything the menu bar is built from, in one language: the bar itself and, flat,
/// the labels of the app and Edit menus.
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
    pub menus: Vec<MenuSpec>,
}

/// An entry of [`BAR`] before translation: label keys in `menu.ftl`.
enum Item {
    Command(&'static str, &'static str),
    Native(NativeItem, &'static str),
    Separator,
}

use Item::{Command, Native, Separator};

/// One menu of [`BAR`]: title key (`None` = the product name), the id macOS gives a
/// special role (the window list in Window, the search field in Help) and entries.
struct Bar {
    title: Option<&'static str>,
    id: Option<&'static str>,
    items: &'static [Item],
}

/// The menu bar.
const BAR: &[Bar] = &[
    Bar {
        title: None,
        id: None,
        items: &[
            Native(NativeItem::About, "menu-app-about"),
            Command(UPDATE_CHECK, "menu-app-check-updates"),
            Separator,
            Command("open-settings", "menu-app-settings"),
            Separator,
            Native(NativeItem::Quit, "menu-app-quit"),
        ],
    },
    Bar {
        title: Some("menu-file"),
        id: None,
        items: &[
            Command("new-request", "menu-file-new-request"),
            Command("new-workspace", "menu-file-new-workspace"),
            Command("open-folder", "menu-file-open-folder"),
            Command("open-workspaces", "menu-file-workspace-settings"),
            Separator,
            Command("import-open", "menu-file-import"),
            Separator,
            Command("save", "menu-file-save"),
            Command("close-tab", "menu-file-close-tab"),
        ],
    },
    Bar {
        title: Some("menu-edit"),
        id: None,
        items: &[
            Command("undo", "menu-edit-undo"),
            Native(NativeItem::Redo, "menu-edit-redo"),
            Separator,
            Native(NativeItem::Cut, "menu-edit-cut"),
            Native(NativeItem::Copy, "menu-edit-copy"),
            Native(NativeItem::Paste, "menu-edit-paste"),
            Native(NativeItem::SelectAll, "menu-edit-select-all"),
        ],
    },
    Bar {
        title: Some("menu-view"),
        id: None,
        items: &[
            Command("palette", "menu-view-palette"),
            Separator,
            Command("toggle-sidebar", "menu-view-toggle-sidebar"),
            Command("toggle-inspector", "menu-view-toggle-inspector"),
            Command("toggle-orientation", "menu-view-stack-panes"),
            Command("toggle-console", "menu-view-console"),
            Command("toggle-environments", "menu-view-environments"),
            Command("toggle-history", "menu-view-history"),
            Command("toggle-assistant", "menu-view-assistant"),
        ],
    },
    Bar {
        title: Some("menu-request"),
        id: None,
        items: &[
            Command("send", "menu-request-send"),
            Separator,
            Command("duplicate", "menu-request-duplicate"),
            Command("copy-curl", "menu-request-copy-curl"),
            Command("request-code", "menu-request-code"),
            Separator,
            Command("save-example", "menu-request-save-example"),
            Command("compare-previous", "menu-request-compare-previous"),
            Command("run-collection", "menu-request-run-folder"),
            Command("load-test", "menu-request-load-test"),
        ],
    },
    Bar {
        title: Some("menu-window"),
        id: Some(WINDOW_SUBMENU_ID),
        items: &[
            Native(NativeItem::Minimize, "menu-window-minimize"),
            Native(NativeItem::Zoom, "menu-window-zoom"),
            Separator,
            Command("detach-tab", "menu-window-detach-tab"),
            Command("open-window", "menu-window-new"),
            Command("api-design", "menu-window-api-design"),
            Command("git-open", "menu-window-git"),
            Command("extensions-open", "menu-window-extensions"),
        ],
    },
    Bar {
        title: Some("menu-help"),
        id: Some(HELP_SUBMENU_ID),
        items: &[Command("cheatsheet", "menu-help-shortcuts")],
    },
];

/// The accelerators the UI sent last (`menu_set_bindings`).
#[derive(Default)]
pub(crate) struct MenuBindings(Mutex<Vec<MenuBinding>>);

/// The menu labels in `lang`, without accelerators.
pub fn labels(lang: &str) -> MenuLabels {
    describe(lang, &[])
}

/// The menu bar in `lang` with the accelerators of `bindings`.
pub fn describe(lang: &str, bindings: &[MenuBinding]) -> MenuLabels {
    let tr = Translator::new(lang);
    let label = |id: &str| tr.message(id, &BTreeMap::new());
    let accelerator = |id: &str| {
        bindings
            .iter()
            .find(|b| b.command == id)
            .and_then(|b| b.accelerator.clone())
    };
    let menus = BAR
        .iter()
        .map(|bar| MenuSpec {
            title: bar.title.map_or_else(|| PRODUCT_NAME.to_owned(), label),
            items: bar
                .items
                .iter()
                .map(|item| match *item {
                    Command(id, key) => MenuEntry::Command {
                        id: id.to_owned(),
                        label: label(key),
                        accelerator: accelerator(id),
                    },
                    Native(item, key) => MenuEntry::Native {
                        item,
                        label: label(key),
                    },
                    Separator => MenuEntry::Separator,
                })
                .collect(),
        })
        .collect();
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
        menus,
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
    let bindings = app
        .state::<MenuBindings>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    install(app, describe(&menu_lang(s), &bindings))
}

/// Takes `bindings` as the items' accelerators; rebuilds the menu when they changed.
pub(crate) fn set_bindings<R: Runtime>(
    app: &AppHandle<R>,
    bindings: Vec<MenuBinding>,
) -> tauri::Result<()> {
    let state = app.state::<MenuBindings>();
    {
        let mut current = state.0.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == bindings {
            return Ok(());
        }
        *current = bindings;
    }
    apply(app, &app.state::<AppState>().idle.user_settings())
}

fn install<R: Runtime>(app: &AppHandle<R>, labels: MenuLabels) -> tauri::Result<()> {
    match app.try_state::<MenuOverride>() {
        Some(over) => (over.0)(labels),
        None => {
            app.set_menu(build(app, &labels.menus)?)?;
        }
    }
    Ok(())
}

/// Item that checks for updates; handled only by the `main` window.
const UPDATE_CHECK: &str = "update-check";

/// Sends a click on app item `id` as `menu://command`: `update-check` to the `main`
/// window, which is focused; any other item to the focused window. OS items and clicks
/// with no target window send nothing.
pub fn on_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let is_command = BAR
        .iter()
        .flat_map(|bar| bar.items)
        .any(|item| matches!(item, Command(c, _) if *c == id));
    if !is_command {
        return;
    }
    let target = if id == UPDATE_CHECK {
        let main = app.get_webview_window(crate::windows::MAIN);
        if let Some(w) = &main {
            let _ = w.set_focus();
        }
        main
    } else {
        app.webview_windows()
            .into_values()
            .find(|w| w.is_focused().unwrap_or(false))
    };
    if let Some(window) = target {
        let payload = MenuCommand {
            command: id.to_owned(),
        };
        let _ = crate::windows::emit_to(app, window.label(), MENU_COMMAND_EVENT, payload);
    }
}

fn build<R: Runtime>(app: &AppHandle<R>, menus: &[MenuSpec]) -> tauri::Result<Menu<R>> {
    let submenus = menus
        .iter()
        .zip(BAR)
        .map(|(spec, bar)| {
            let items = spec
                .items
                .iter()
                .map(|e| entry(app, e))
                .collect::<tauri::Result<Vec<_>>>()?;
            let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|k| k as _).collect();
            match bar.id {
                Some(id) => Submenu::with_id_and_items(app, id, &spec.title, true, &refs),
                None => Submenu::with_items(app, &spec.title, true, &refs),
            }
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<R>> = submenus.iter().map(|s| s as _).collect();
    Menu::with_items(app, &refs)
}

fn entry<R: Runtime>(app: &AppHandle<R>, e: &MenuEntry) -> tauri::Result<MenuItemKind<R>> {
    Ok(match e {
        MenuEntry::Command {
            id,
            label,
            accelerator,
        } => MenuItemKind::MenuItem(MenuItem::with_id(
            app,
            id.as_str(),
            label,
            true,
            accelerator.as_deref(),
        )?),
        MenuEntry::Native { item, label } => {
            let text = Some(label.as_str());
            MenuItemKind::Predefined(match item {
                NativeItem::About => PredefinedMenuItem::about(app, text, None)?,
                NativeItem::Quit => PredefinedMenuItem::quit(app, text)?,
                NativeItem::Redo => PredefinedMenuItem::redo(app, text)?,
                NativeItem::Cut => PredefinedMenuItem::cut(app, text)?,
                NativeItem::Copy => PredefinedMenuItem::copy(app, text)?,
                NativeItem::Paste => PredefinedMenuItem::paste(app, text)?,
                NativeItem::SelectAll => PredefinedMenuItem::select_all(app, text)?,
                NativeItem::Minimize => PredefinedMenuItem::minimize(app, text)?,
                NativeItem::Zoom => PredefinedMenuItem::maximize(app, text)?,
            })
        }
        MenuEntry::Separator => MenuItemKind::Predefined(PredefinedMenuItem::separator(app)?),
    })
}
