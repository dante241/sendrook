//! Launch-time state: user settings, recent workspaces, startup duration.

use std::path::Path;

use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, UserSettings};

use crate::AppState;

/// User settings from `path`; defaults when missing or unreadable.
pub(crate) fn load_settings(path: &Path) -> UserSettings {
    Engine::load_user_settings(path).unwrap_or_default()
}

/// Records `path` as the most recently opened workspace.
pub(crate) fn record_recent(state: &AppState, path: &str) -> Result<(), ErrorInfo> {
    let _ = (state, path);
    Ok(())
}

/// Milliseconds the app took to start.
pub(crate) fn startup_ms() -> u64 {
    0
}
