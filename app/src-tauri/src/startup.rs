//! Launch-time state: user settings, recent workspaces, startup duration.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, UserSettings};

use crate::{AppState, error_info};

/// When the app began starting: the settings load is its first step.
static STARTED: OnceLock<Instant> = OnceLock::new();
/// Startup duration, fixed at its first read (the UI reads it once it is shown).
static STARTUP_MS: OnceLock<u64> = OnceLock::new();

/// User settings from `path`; defaults when missing or unreadable.
pub(crate) fn load_settings(path: &Path) -> UserSettings {
    STARTED.get_or_init(Instant::now);
    Engine::load_user_settings(path).unwrap_or_default()
}

/// Records `path` as the most recently opened workspace, in the engine and in
/// `settings.json`.
pub(crate) fn record_recent(state: &AppState, path: &str) -> Result<(), ErrorInfo> {
    let mut settings = state.engine.user_settings();
    settings.push_recent(path);
    Engine::save_user_settings(&state.settings_path, &settings).map_err(error_info)?;
    state.engine.set_user_settings(settings);
    Ok(())
}

/// Milliseconds the app took to start, rounded up.
pub(crate) fn startup_ms() -> u64 {
    *STARTUP_MS.get_or_init(|| {
        let micros = STARTED.get_or_init(Instant::now).elapsed().as_micros();
        u64::try_from(micros.div_ceil(1000)).unwrap_or(u64::MAX)
    })
}
