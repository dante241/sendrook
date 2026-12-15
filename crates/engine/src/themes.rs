//! Colour themes: the built-in themes, the per-machine theme store
//! (`<settings dir>/themes/`), themes registered by plugins and the theme in use.

mod parse;

use std::path::PathBuf;
use std::sync::{PoisonError, RwLock};

use sendrook_model::{
    ActiveTheme, Diagnostic, THEME_SCHEMA, Theme, ThemeCatalog, ThemeDef, ThemeInfo, ThemePreview,
    ThemeRemoved, ThemeSource, ThemeSwatch, ThemeVariant,
};

pub use parse::{normalized_json, parse_theme};

use crate::{Engine, EngineError};

/// Colour keys a theme variant may set (token names without `--`).
pub const THEME_COLOR_KEYS: &[&str] = &[
    "bg",
    "bg-2",
    "bg-3",
    "bg-sheet",
    "bg-elev",
    "bg-sidebar",
    "bg-toolbar",
    "bg-menu",
    "card",
    "fg",
    "fg-2",
    "fg-3",
    "fg-ph",
    "sep",
    "accent",
    "link",
    "ok",
    "warn",
    "err",
    "m-get",
    "m-post",
    "m-put",
    "m-patch",
    "m-del",
    "m-other",
    "c-key",
    "c-str",
    "c-num",
    "c-kw",
    "c-dim",
];
/// Font keys a theme variant may set.
pub const THEME_FONT_KEYS: &[&str] = &["ui", "mono"];
/// Largest theme file read.
pub const THEME_FILE_LIMIT: u64 = 65_536;
pub const THEME_FILE_EXT: &str = ".sendrook-theme.json";
/// Folder of installed theme files, under the settings folder.
pub const THEMES_DIR: &str = "themes";
pub const BUILTIN_DEFAULT: &str = "builtin:sendrook-default";
pub const BUILTIN_NORD: &str = "builtin:nord";
/// Id prefix of themes registered from outside the store (plugins).
pub const EXTERNAL_PREFIX: &str = "plugin:";

/// Theme state shared by every engine of the process: the theme in use, as last
/// resolved from the `color_theme` setting.
pub(crate) struct ThemeRegistry {
    active: RwLock<ActiveTheme>,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        ThemeRegistry {
            active: RwLock::new(default_active()),
        }
    }
}

/// Sendrook Default: both variants empty (the app's own tokens), fixed swatch.
fn default_active() -> ActiveTheme {
    let name = "Sendrook Default".to_owned();
    ActiveTheme {
        info: ThemeInfo {
            id: BUILTIN_DEFAULT.to_owned(),
            name: name.clone(),
            author: None,
            source: ThemeSource::Builtin,
            light: true,
            dark: true,
            swatch: ThemeSwatch {
                side: Some("#e6e6ea".to_owned()),
                main: Some("#ffffff".to_owned()),
            },
        },
        def: ThemeDef {
            schema: THEME_SCHEMA.to_owned(),
            name,
            author: None,
            light: Some(ThemeVariant::default()),
            dark: Some(ThemeVariant::default()),
        },
        forced: None,
    }
}

impl Engine {
    /// Every installed theme (built-in, store, registered), read again from the store.
    pub async fn themes(&self) -> Result<ThemeCatalog, EngineError> {
        todo!()
    }

    /// The theme in use.
    pub fn active_theme(&self) -> ActiveTheme {
        self.shared
            .themes
            .active
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The mode windows show: the `theme` setting, unless the theme in use has a
    /// single variant.
    pub fn effective_mode(&self) -> Theme {
        sendrook_model::effective_mode(self.shared.user_settings().theme, &self.active_theme().def)
    }

    /// The theme file at `path`, read without installing it.
    pub async fn theme_preview(&self, path: PathBuf) -> Result<ThemePreview, EngineError> {
        let _ = path;
        todo!()
    }

    /// Installs the theme file at `path` into the store; `replace` overwrites the
    /// installed theme with the same name.
    pub async fn theme_install(
        &self,
        path: PathBuf,
        replace: bool,
    ) -> Result<ThemeInfo, EngineError> {
        let _ = (path, replace);
        todo!()
    }

    /// Moves the installed theme `id` to the trash.
    pub async fn theme_remove(&self, id: &str) -> Result<ThemeRemoved, EngineError> {
        let _ = id;
        todo!()
    }

    /// Writes theme `id` as normalized JSON to `path`.
    pub async fn theme_export(&self, id: &str, path: PathBuf) -> Result<(), EngineError> {
        let _ = (id, path);
        todo!()
    }

    /// Registers theme `id` (`plugin:…`) from `bytes`.
    pub async fn register_external_theme(
        &self,
        id: &str,
        source: ThemeSource,
        bytes: &[u8],
    ) -> Result<Vec<Diagnostic>, EngineError> {
        let _ = (id, source, bytes);
        todo!()
    }

    /// Drops registered theme `id`; whether it was registered.
    pub fn unregister_external_theme(&self, id: &str) -> bool {
        let _ = id;
        todo!()
    }
}
