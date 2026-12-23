//! Where the desktop app keeps its data, for every adapter that must agree with it
//! (the CLI reads the same user settings, so trust given in one holds in the other).

use std::env;
use std::io;
use std::path::{Path, PathBuf};

use crate::EngineError;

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

/// Replaces `path` by its resolved form, or fails when that lies outside `root`. A path
/// that cannot be resolved (unreadable, symlink loop) is kept for the transport to report.
pub(crate) fn checked(root: &Path, path: &mut PathBuf) -> Result<(), EngineError> {
    let Ok(real) = real_path(path, 0) else {
        return Ok(());
    };
    if !real.starts_with(root) {
        return Err(EngineError::PathOutside { path: real });
    }
    *path = real;
    Ok(())
}

/// `path` with every symlink resolved, also when it or a link target does not exist:
/// a dangling link resolves to where it points, a missing tail is appended to its
/// resolved parent.
fn real_path(path: &Path, hops: u8) -> io::Result<PathBuf> {
    let err = match dunce::canonicalize(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && hops < 40 => e,
        done => return done,
    };
    let parent = path.parent().ok_or(err)?;
    if let Ok(target) = std::fs::read_link(path) {
        return real_path(&parent.join(target), hops + 1);
    }
    let real_parent = real_path(parent, hops)?;
    Ok(match path.file_name() {
        Some(name) => real_parent.join(name),
        // `<parent>/..`
        None => real_parent
            .parent()
            .map_or_else(|| real_parent.clone(), Path::to_path_buf),
    })
}

pub(crate) fn canonical_root(root: &Path) -> PathBuf {
    dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}
