//! Settings layers (user → workspace → … → request) and per-checkout local state.

use std::path::Path;
use std::sync::PoisonError;

use sendrook_model::{LocalState, RequestSettings, SettingsExplain, SettingsTarget, UserSettings};

use crate::{Engine, EngineError};

impl Engine {
    /// Sets the settings stored on `target` and explains the result.
    pub async fn set_settings(
        &self,
        _target: SettingsTarget,
        _s: RequestSettings,
    ) -> Result<SettingsExplain, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Effective settings of `target` and where each value comes from.
    pub async fn settings_explain(
        &self,
        _target: SettingsTarget,
    ) -> Result<SettingsExplain, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn local_state(&self) -> Result<LocalState, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn set_local_state(&self, _s: LocalState) -> Result<(), EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Settings file at `path`; a missing file gives the defaults.
    pub fn load_user_settings(_path: &Path) -> Result<UserSettings, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Writes `s` to `path` atomically.
    pub fn save_user_settings(_path: &Path, _s: &UserSettings) -> Result<(), EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub fn set_user_settings(&self, s: UserSettings) {
        *self.user.write().unwrap_or_else(PoisonError::into_inner) = s;
    }

    pub fn user_settings(&self) -> UserSettings {
        self.user
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
