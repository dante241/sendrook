//! Where files a save drops go: the `TrashBin` port and the OS Trash behind it.

use std::io;
use std::path::PathBuf;

/// Takes files a save no longer needs (absolute paths); an error means some may
/// still be in place, and the caller deletes those itself.
pub trait TrashBin: Send + Sync {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()>;
}

/// The operating system's Trash. On macOS files go through `NSFileManager`, never
/// Finder/AppleScript (no permission prompt, no sound).
pub struct OsTrash(::trash::TrashContext);

impl OsTrash {
    pub fn new() -> OsTrash {
        #[allow(unused_mut)]
        let mut ctx = ::trash::TrashContext::default();
        #[cfg(target_os = "macos")]
        {
            use ::trash::macos::{DeleteMethod, TrashContextExtMacos};
            ctx.set_delete_method(DeleteMethod::NsFileManager);
        }
        OsTrash(ctx)
    }
}

impl Default for OsTrash {
    fn default() -> Self {
        OsTrash::new()
    }
}

impl TrashBin for OsTrash {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        self.0.delete_all(paths).map_err(io::Error::other)
    }
}
