//! Launch-time state: user settings, recent workspaces, startup duration.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use sendrook_engine::Engine;
use sendrook_model::{ErrorInfo, UserSettings};

use crate::{AppState, error_info};

/// When the process began starting ([`mark_started`] at the top of `run`).
static STARTED: OnceLock<Instant> = OnceLock::new();
/// Startup duration, fixed at its first read (the UI reads it once it is shown).
static STARTUP_MS: OnceLock<u64> = OnceLock::new();

/// Records now as the moment the app started; later calls keep the first moment.
pub(crate) fn mark_started() {
    STARTED.get_or_init(Instant::now);
}

/// User settings from `path`, and why they could not be loaded: defaults are used then,
/// and the file is left as is for the user to fix.
pub(crate) fn load_settings(path: &Path) -> (UserSettings, Option<ErrorInfo>) {
    match Engine::load_user_settings(path) {
        Ok(settings) => (settings, None),
        Err(e) => (UserSettings::default(), Some(error_info(e))),
    }
}

/// Records `path` as the most recently opened workspace, in the engine and in
/// `settings.json` — unless that file does not load: it is only replaced when the user
/// changes a setting.
pub(crate) fn record_recent(state: &AppState, path: &str) -> Result<(), ErrorInfo> {
    let _write = state.settings_write();
    let mut settings = state.engine.user_settings();
    settings.push_recent(path);
    if Engine::load_user_settings(&state.settings_path).is_ok() {
        Engine::save_user_settings(&state.settings_path, &settings).map_err(error_info)?;
    }
    state.engine.set_user_settings(settings);
    Ok(())
}

/// Milliseconds the app took to start, rounded up; the first call logs `startup_ms=<n>`.
pub(crate) fn startup_ms() -> u64 {
    *STARTUP_MS.get_or_init(|| {
        let micros = STARTED.get_or_init(Instant::now).elapsed().as_micros();
        let ms = u64::try_from(micros.div_ceil(1000)).unwrap_or(u64::MAX);
        eprintln!("startup_ms={ms}");
        ms
    })
}
