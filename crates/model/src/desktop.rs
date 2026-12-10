//! Multi-window desktop state: per-window tabs, window targets, tab transfer.

use serde::{Deserialize, Deserializer, Serialize};

use crate::{Extra, Id, ResponseView, UserSettings};

/// User settings with a revision that increases on every accepted change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SettingsSnapshot {
    pub settings: UserSettings,
    pub revision: u64,
}

/// An open tab; `tab_id` is unique within its window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WindowTab {
    pub tab_id: String,
    pub request_id: Id,
    pub pinned: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Pane {
    #[default]
    Primary,
    Secondary,
}

/// A pane name this version does not know (written by a newer one) reads as the
/// default pane instead of failing the whole file.
fn pane_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Pane, D::Error> {
    Ok(Pane::deserialize(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// Tabs of one window, stored under its window key in `local.yaml`, and how the
/// window shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct WindowLocalState {
    pub tabs: Vec<WindowTab>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_tab: Option<String>,
    #[serde(deserialize_with = "pane_or_default")]
    #[cfg_attr(feature = "specta", specta(type = Pane))]
    pub focused_pane: Pane,
    /// The window hides its response pane (the inspector); written only when set.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inspector_hidden: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

/// What a new window opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WindowTarget {
    Workspace { path: String },
    Request { request_id: Id },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WindowReceipt {
    pub label: String,
    pub transfer_id: Option<Id>,
}

/// Everything a freshly opened window needs to render its first frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WindowBootstrap {
    pub label: String,
    pub window_key: String,
    pub workspace: Option<String>,
    pub tabs: Vec<WindowTab>,
    pub active_tab: Option<String>,
    pub secondary_tab: Option<String>,
    pub settings: SettingsSnapshot,
    /// Pending transfer whose target is this window: pass it to `window_ready`.
    pub transfer_id: Option<Id>,
    /// The workspace the main window opens when it starts without one (`None` =
    /// Welcome): see `UserSettings::show_welcome`.
    pub startup_workspace: Option<String>,
}

/// A tab moved to another window, with its last response if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TabTransfer {
    pub tab: WindowTab,
    pub response: Option<ResponseView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TabDetached {
    pub tab_id: String,
}
