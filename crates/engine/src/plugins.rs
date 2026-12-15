//! WASM plugins: the per-machine store (`<settings dir>/plugins/<id>/`), install and
//! approval, calls into the sandbox and what each kind adds (auth, template
//! functions, importers, themes). The registry lives on [`EngineShared`] so every
//! engine of the process sees the same store.
//!
//! [`EngineShared`]: crate::EngineShared

pub(crate) mod auth;
pub(crate) mod call;
pub(crate) mod functions;
pub(crate) mod import;
mod lifecycle;
pub(crate) mod net;
mod store;
pub(crate) mod vars;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use sendrook_model::{InstalledPlugin, PluginManifest, PluginStatus, UserSettings};

pub use sendrook_plugin::{
    Export, PluginError, embedded_manifest, glob_valid, host_allowed, parse_manifest,
    validate_module,
};

use crate::themes::ThemeRegistry;
use crate::{EngineError, SharedOptions};

/// Folder of the plugin store, under the settings folder.
pub const PLUGINS_DIR: &str = "plugins";
pub const PLUGIN_MANIFEST_FILE: &str = "plugin.json";
pub const PLUGIN_MODULE_FILE: &str = "plugin.wasm";
/// Requests a plugin may send in one call; the next one is refused.
pub const NETWORK_MAX_REQUESTS: usize = 20;
/// Largest response body a plugin receives; longer ones are cut and marked `truncated`.
pub const NETWORK_BODY_LIMIT: usize = 8_388_608;
/// Longest plugin log line kept, in bytes.
pub const LOG_LINE_LIMIT: usize = 4096;
/// Plugin log lines kept per call.
pub const LOG_LINES_MAX: usize = 500;
/// Largest text an importer plugin is asked about.
pub const IMPORT_TEXT_LIMIT: usize = 8_388_608;

/// An installed plugin whose store folder is readable.
#[derive(Debug, Clone)]
pub(crate) struct InstalledEntry {
    pub(crate) installed: InstalledPlugin,
    pub(crate) manifest: PluginManifest,
    pub(crate) dir: PathBuf,
}

/// Installed plugins of the process and the sandbox, created on the first call.
#[derive(Default)]
pub(crate) struct PluginRegistry {
    entries: RwLock<Vec<InstalledEntry>>,
    /// The wasmtime engine; created by the first plugin call, never at start.
    #[expect(dead_code, reason = "the first plugin call creates it (M11B T9)")]
    pub(crate) runtime: OnceLock<sendrook_plugin::Runtime>,
}

impl PluginRegistry {
    /// The entry of plugin `id`, if installed and readable.
    pub(crate) fn installed(&self, id: &str) -> Option<InstalledEntry> {
        self.read().iter().find(|e| e.installed.id == id).cloned()
    }

    /// Entries of the enabled plugins.
    #[expect(
        dead_code,
        reason = "functions, importers and the catalog read it (M11B T8+)"
    )]
    pub(crate) fn enabled(&self) -> Vec<InstalledEntry> {
        self.read()
            .iter()
            .filter(|e| e.installed.status == PluginStatus::Enabled)
            .cloned()
            .collect()
    }

    /// The `sha256` and module bytes of plugin `id`.
    #[expect(dead_code, reason = "plugin calls read the module (M11B T9)")]
    pub(crate) fn wasm(&self, id: &str) -> Result<(String, Arc<[u8]>), EngineError> {
        let entry = self
            .installed(id)
            .ok_or_else(|| EngineError::PluginNotInstalled {
                plugin: id.to_owned(),
            })?;
        let bytes = std::fs::read(entry.dir.join(PLUGIN_MODULE_FILE)).map_err(|_| {
            EngineError::PluginNotInstalled {
                plugin: id.to_owned(),
            }
        })?;
        Ok((entry.installed.sha256, bytes.into()))
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Vec<InstalledEntry>> {
        self.entries.read().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Startup hook, called by `EngineShared::new` before settings load. Synchronous: it
/// compiles nothing and never creates the wasmtime Engine. It returns an empty
/// registry until the plugin store reader exists; reading the store, checking each
/// row's sha and folder, and registering plugin themes all land with plugin install.
pub(crate) fn load(
    _options: &SharedOptions,
    _user: &mut UserSettings,
    _themes: &ThemeRegistry,
) -> PluginRegistry {
    PluginRegistry::default()
}

/// Plugin log lines as kept: each cut at a character boundary to at most
/// [`LOG_LINE_LIMIT`] bytes, at most [`LOG_LINES_MAX`] lines.
#[expect(dead_code, reason = "plugin logs go to the console (M11B T11)")]
pub(crate) fn cap_logs(mut lines: Vec<String>) -> Vec<String> {
    lines.truncate(LOG_LINES_MAX);
    for line in &mut lines {
        if line.len() > LOG_LINE_LIMIT {
            let mut end = LOG_LINE_LIMIT;
            while !line.is_char_boundary(end) {
                end -= 1;
            }
            line.truncate(end);
        }
    }
    lines
}
