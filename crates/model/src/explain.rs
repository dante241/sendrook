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

/// Merges `layers` (lowest priority first) and records the source of each value;
/// a value no layer sets comes from `Default`.
pub fn explain(layers: &[(SettingsLevel, String, RequestSettings)]) -> SettingsExplain {
    let mut merged = RequestSettings::default();
    let mut sources = SettingsSources::default();
    for (level, _, s) in layers {
        let mark = |set: bool, source: &mut SettingsLevel| {
            if set {
                *source = *level;
            }
        };
        mark(s.timeout_ms.is_some(), &mut sources.timeout_ms);
        mark(s.follow_redirects.is_some(), &mut sources.follow_redirects);
        mark(s.max_redirects.is_some(), &mut sources.max_redirects);
        mark(s.verify_tls.is_some(), &mut sources.verify_tls);
        mark(s.proxy.is_some(), &mut sources.proxy);
        mark(s.client_cert.is_some(), &mut sources.client_cert);
        mark(s.spill_bytes.is_some(), &mut sources.spill_bytes);
        merged = merged.overlay(s);
    }
    SettingsExplain {
        effective: merged.effective(),
        sources,
        levels: layers.to_vec(),
    }
}
