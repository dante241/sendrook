use serde::{Deserialize, Serialize};

use crate::{Extra, RequestSettings};

/// Per-machine preferences (never stored in a workspace).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct UserSettings {
    /// `None` = follow the system locale.
    pub language: Option<String>,
    pub theme: Theme,
    pub editor_font: Option<String>,
    pub editor_font_size: u16,
    pub ui_zoom_pct: u16,
    pub layout: LayoutPrefs,
    /// Lowest settings layer, under the workspace.
    pub defaults: RequestSettings,
    pub ca_cert_path: Option<String>,
    /// Larger response bodies are shown paged instead of in the editor.
    pub display_limit_bytes: u64,
    pub allow_outside_workspace: bool,
    /// Most recent first, at most 10.
    pub recent_workspaces: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            language: None,
            theme: Theme::default(),
            editor_font: None,
            editor_font_size: 13,
            ui_zoom_pct: 100,
            layout: LayoutPrefs::default(),
            defaults: RequestSettings::default(),
            ca_cert_path: None,
            display_limit_bytes: 2 * 1024 * 1024,
            allow_outside_workspace: false,
            recent_workspaces: Vec::new(),
            extra: Extra::new(),
        }
    }
}

impl UserSettings {
    /// Moves `path` to the front of `recent_workspaces` (no duplicates, at most 10).
    pub fn push_recent(&mut self, path: &str) {
        self.recent_workspaces.retain(|p| p != path);
        self.recent_workspaces.insert(0, path.to_string());
        self.recent_workspaces.truncate(10);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct LayoutPrefs {
    pub orientation: Orientation,
    pub sidebar_visible: bool,
    pub sidebar_px: u32,
    /// Request pane share of the split, 0..1.
    pub split_ratio: f32,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            orientation: Orientation::default(),
            sidebar_visible: true,
            sidebar_px: 260,
            split_ratio: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Orientation {
    #[default]
    Vertical,
    Horizontal,
}
