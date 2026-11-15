use serde::{Deserialize, Serialize};

use crate::{EffectiveSettings, Id, RequestSettings};

/// Where a setting value comes from, lowest priority first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SettingsLevel {
    #[default]
    Default,
    User,
    Workspace,
    Collection(Id),
    Folder(Id),
    Request(Id),
}

/// The level that supplied each field of [`EffectiveSettings`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SettingsSources {
    pub timeout_ms: SettingsLevel,
    pub follow_redirects: SettingsLevel,
    pub max_redirects: SettingsLevel,
    pub verify_tls: SettingsLevel,
    pub proxy: SettingsLevel,
    pub client_cert: SettingsLevel,
    pub spill_bytes: SettingsLevel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SettingsExplain {
    pub effective: EffectiveSettings,
    pub sources: SettingsSources,
    /// `(level, display name, settings set at that level)`, lowest priority first.
    pub levels: Vec<(SettingsLevel, String, RequestSettings)>,
}

/// Merges `layers` (lowest priority first) and records the source of each value.
pub fn explain(_layers: &[(SettingsLevel, String, RequestSettings)]) -> SettingsExplain {
    SettingsExplain::default()
}
