//! Where the desktop app keeps its data, for every adapter that must agree with it
//! (the CLI reads the same user settings, so trust given in one holds in the other).

use std::env;
use std::path::PathBuf;

/// Bundle identifier of the desktop app (`identifier` in `tauri.conf.json`).
pub const APP_IDENTIFIER: &str = "dev.sendrook.app";

/// The default data folder of the app with bundle `identifier`, as Tauri's
/// `app_data_dir` resolves it: the platform data directory joined with the identifier.
/// `None` when the platform data directory cannot be located.
pub fn default_data_dir(identifier: &str) -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::home_dir().map(|h| h.join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|h| h.join(".local/share")))
    };
    Some(base?.join(identifier))
}
