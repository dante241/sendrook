//! App update checks: the per-machine switch, the skipped version and the pure rule
//! deciding when a check is due.

use serde::{Deserialize, Serialize};

/// Minimum time between two automatic update checks (24 h).
pub const UPDATE_CHECK_INTERVAL_MS: i64 = 86_400_000;

/// `UserSettings.updates`: automatic checks on by default, nothing skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct UpdateSettings {
    pub check: bool,
    pub skipped_version: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            check: true,
            skipped_version: None,
        }
    }
}

impl UpdateSettings {
    /// Nothing differs from the default (the settings file then has no `updates` key).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// An automatic check should run now: the switch is on and the last check is
    /// missing, at least 24 h old, or in the future (clock moved back).
    pub fn check_due(&self, last_check_ms: Option<i64>, now_ms: i64) -> bool {
        if !self.check {
            return false;
        }
        match last_check_ms {
            None => true,
            Some(last) => last > now_ms || now_ms.saturating_sub(last) >= UPDATE_CHECK_INTERVAL_MS,
        }
    }

    /// `version` may be offered: it is not the version the user skipped.
    pub fn offers(&self, version: &str) -> bool {
        self.skipped_version.as_deref() != Some(version)
    }
}
