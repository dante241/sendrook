use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    AiSettings, Extra, HistorySettings, InstalledPlugin, McpServerSettings, Monitor,
    NetworkSettings, PendingDataDir, RequestSettings, SavedLoadTest, SavedMock, TrustedWorkspace,
    UpdateSettings, is_false,
};

/// Per-machine preferences (never stored in a workspace).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct UserSettings {
    /// `None` = follow the system locale.
    pub language: Option<String>,
    pub theme: Theme,
    /// Colour theme id (`builtin:<name>`, `file:<slug>`, `plugin:<id>`); `None` =
    /// `builtin:sendrook-default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_theme: Option<String>,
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
    pub network: NetworkSettings,
    /// Custom key bindings by command id; unknown ids are kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shortcuts: BTreeMap<String, Vec<ShortcutBinding>>,
    /// The first-run panel was shown; a file written before the flag existed reads as seen.
    #[serde(default = "default_true")]
    pub onboarding_seen: bool,
    /// The app starts on the Welcome window; `false` opens the most recent workspace that
    /// still exists instead (Welcome when none does).
    pub show_welcome: bool,
    pub http: HttpSettings,
    /// What happens to an open request whose file changes on disk; a workspace's own
    /// choice (`local.yaml`) wins.
    pub file_change: FileChangePolicy,
    pub history: HistorySettings,
    /// Data folder chosen by the user; `None` = the default folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<String>,
    /// Data folder switch waiting for the next start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_data_dir: Option<PendingDataDir>,
    /// Workspace roots whose scripts run without asking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_workspaces: Vec<TrustedWorkspace>,
    /// Saved load tests of every workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_tests: Vec<SavedLoadTest>,
    /// Scheduled monitors of every workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<Monitor>,
    /// Saved mock servers of every workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mock_servers: Vec<SavedMock>,
    /// Installed WASM plugins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<InstalledPlugin>,
    /// The assistant; off by default.
    #[serde(default, skip_serializing_if = "AiSettings::is_default")]
    pub ai: AiSettings,
    /// Sendrook as a local MCP server; off by default.
    #[serde(default, skip_serializing_if = "McpServerSettings::is_default")]
    pub mcp_server: McpServerSettings,
    /// Automatic update checks; on by default.
    #[serde(default, skip_serializing_if = "UpdateSettings::is_default")]
    pub updates: UpdateSettings,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            language: None,
            theme: Theme::default(),
            color_theme: None,
            editor_font: None,
            editor_font_size: 13,
            ui_zoom_pct: 100,
            layout: LayoutPrefs::default(),
            defaults: RequestSettings::default(),
            ca_cert_path: None,
            network: NetworkSettings::default(),
            display_limit_bytes: 2 * 1024 * 1024,
            allow_outside_workspace: false,
            recent_workspaces: Vec::new(),
            shortcuts: BTreeMap::new(),
            onboarding_seen: false,
            show_welcome: true,
            http: HttpSettings::default(),
            file_change: FileChangePolicy::default(),
            history: HistorySettings::default(),
            data_dir: None,
            pending_data_dir: None,
            trusted_workspaces: Vec::new(),
            load_tests: Vec::new(),
            monitors: Vec::new(),
            mock_servers: Vec::new(),
            plugins: Vec::new(),
            ai: AiSettings::default(),
            mcp_server: McpServerSettings::default(),
            updates: UpdateSettings::default(),
            extra: Extra::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

impl UserSettings {
    /// Moves `path` to the front of `recent_workspaces` (no duplicates, at most 10).
    pub fn push_recent(&mut self, path: &str) {
        self.recent_workspaces.retain(|p| p != path);
        self.recent_workspaces.insert(0, path.to_string());
        self.recent_workspaces.truncate(10);
    }
}

/// How responses are received, for every send of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct HttpSettings {
    /// Ask for compressed bodies and decode them; `false` sends no automatic
    /// `Accept-Encoding` and keeps a compressed body as received.
    pub decompress: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for HttpSettings {
    fn default() -> Self {
        Self {
            decompress: true,
            extra: Extra::new(),
        }
    }
}

/// What happens to a request with unsaved edits whose file changes on disk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FileChangePolicy {
    /// The edits stay and the request is marked in conflict for the user to decide.
    #[default]
    Ask,
    /// Edits that leave the request as it was saved are dropped and the file is
    /// reloaded without asking; real edits are marked in conflict as with `Ask`.
    ReloadIfClean,
    /// The edits stay and nothing asks; saving writes them over the file.
    KeepMine,
}

/// One key combination; `code` is the physical key (`KeyboardEvent.code`) when bound by position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShortcutBinding {
    pub key: String,
    pub code: Option<String>,
    pub mod_key: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Control key itself (⌃ on macOS); same as `mod_key` elsewhere.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ctrl: bool,
}

/// Native menu item `command` with its accelerator (`None` = no shortcut).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MenuBinding {
    pub command: String,
    pub accelerator: Option<String>,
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
    /// Share of the first request pane when two requests are side by side, 0..1.
    pub request_split_ratio: f32,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            orientation: Orientation::default(),
            sidebar_visible: true,
            sidebar_px: 260,
            split_ratio: 0.5,
            request_split_ratio: 0.5,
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
