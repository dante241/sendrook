//! Colour themes: the theme file format and what the app shows of installed themes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, SettingsSnapshot, Theme};

/// `schema` of every theme file this version reads.
pub const THEME_SCHEMA: &str = "sendrook.theme/1";

/// Font family names of a theme variant, 1-4 each; an empty list keeps the app font.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeFonts {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mono: Vec<String>,
}

impl ThemeFonts {
    pub fn is_empty(&self) -> bool {
        self.ui.is_empty() && self.mono.is_empty()
    }
}

/// Colours (by token name without `--`, e.g. `bg`, `fg-2`) and fonts of one mode.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeVariant {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "ThemeFonts::is_empty")]
    pub fonts: ThemeFonts,
}

/// A theme file: at least one of `light` and `dark`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeDef {
    pub schema: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<ThemeVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<ThemeVariant>,
}

/// Where a theme comes from; `file` is the file name in the theme store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ThemeSource {
    Builtin,
    File { file: String },
    Plugin { plugin_id: String },
}

/// Sidebar and main colours of the variant a theme is shown with; `None` = the
/// app's default token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeSwatch {
    pub side: Option<String>,
    pub main: Option<String>,
}

/// An installed theme as listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub source: ThemeSource,
    pub light: bool,
    pub dark: bool,
    pub swatch: ThemeSwatch,
}

/// The theme in use; `forced` is the mode a single-variant theme imposes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ActiveTheme {
    pub info: ThemeInfo,
    pub def: ThemeDef,
    pub forced: Option<Theme>,
}

/// Every installed theme, the one in use and what went wrong reading them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeCatalog {
    pub themes: Vec<ThemeInfo>,
    pub active: ActiveTheme,
    pub warnings: Vec<Diagnostic>,
}

/// A theme file read before installing it; `replaces` is the id of an installed
/// theme with the same name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemePreview {
    pub info: ThemeInfo,
    pub def: ThemeDef,
    pub warnings: Vec<Diagnostic>,
    pub replaces: Option<String>,
}

/// A removed theme; `settings` is set when the theme was in use and the
/// settings went back to the default theme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ThemeRemoved {
    pub warnings: Vec<Diagnostic>,
    pub settings: Option<SettingsSnapshot>,
}

/// The mode the app shows with `def`: a theme with only one variant forces it,
/// otherwise the chosen `mode`.
pub fn effective_mode(mode: Theme, def: &ThemeDef) -> Theme {
    match (&def.light, &def.dark) {
        (None, Some(_)) => Theme::Dark,
        (Some(_), None) => Theme::Light,
        _ => mode,
    }
}

#[cfg(test)]
mod tests;
