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

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use sendrook_model::{
    Diagnostic, InstalledPlugin, PluginAuthTypeInfo, PluginCatalog, PluginGrants, PluginInfo,
    PluginLimitsInfo, PluginManifest, PluginStatus, ThemeSource, UserSettings,
};
use serde_json::Value;

pub use sendrook_plugin::{
    Export, PluginError, embedded_manifest, glob_valid, host_allowed, parse_manifest,
    validate_module,
};

use crate::themes::ThemeRegistry;
use crate::{EngineError, PluginLimits, SharedOptions};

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
    /// Plugins whose files changed on disk since start; warned about while `new`.
    changed: RwLock<BTreeSet<String>>,
    /// The wasmtime engine; created by the first plugin call, never at start.
    pub(crate) runtime: OnceLock<sendrook_plugin::Runtime>,
    /// Held by every change of the installed plugins (catalog rescan, install,
    /// approval, removal), so a rescan never writes back rows read before one.
    pub(crate) ops: tokio::sync::Mutex<()>,
}

impl PluginRegistry {
    /// The entry of plugin `id`, if installed and readable.
    pub(crate) fn installed(&self, id: &str) -> Option<InstalledEntry> {
        self.read().iter().find(|e| e.installed.id == id).cloned()
    }

    /// Entries of the enabled plugins.
    pub(crate) fn enabled(&self) -> Vec<InstalledEntry> {
        self.read()
            .iter()
            .filter(|e| e.installed.status == PluginStatus::Enabled)
            .cloned()
            .collect()
    }

    /// The `sha256` and module bytes of plugin `id`, read from the store and hashed
    /// again: files that no longer match the approved sha make the plugin `new` with
    /// no grants (until the next rescan saves it) and fail with `plugin.disabled`.
    pub(crate) fn wasm(&self, id: &str) -> Result<(String, Arc<[u8]>), EngineError> {
        let not_installed = || EngineError::PluginNotInstalled {
            plugin: id.to_owned(),
        };
        let entry = self.installed(id).ok_or_else(not_installed)?;
        let json = fs::read(entry.dir.join(PLUGIN_MANIFEST_FILE)).map_err(|_| not_installed())?;
        let bytes = fs::read(entry.dir.join(PLUGIN_MODULE_FILE)).map_err(|_| not_installed())?;
        if sha256(&json, &bytes) != entry.installed.sha256 {
            self.mark_changed(id);
            return Err(EngineError::PluginDisabled {
                plugin: id.to_owned(),
            });
        }
        Ok((entry.installed.sha256, bytes.into()))
    }

    /// Plugin `id` as the rescan leaves a row whose files changed: `new`, no grants.
    fn mark_changed(&self, id: &str) {
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(e) = entries.iter_mut().find(|e| e.installed.id == id) {
            e.installed.status = PluginStatus::New;
            e.installed.grants = PluginGrants::default();
        }
        drop(entries);
        self.changed_ids_mut().insert(id.to_owned());
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Vec<InstalledEntry>> {
        self.entries.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, entries: Vec<InstalledEntry>) {
        *self.entries.write().unwrap_or_else(PoisonError::into_inner) = entries;
    }

    /// Adds `entry` (a new install), replacing the one of the same id.
    fn put(&self, entry: InstalledEntry) {
        self.changed_ids_mut().remove(&entry.installed.id);
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        match entries
            .iter_mut()
            .find(|e| e.installed.id == entry.installed.id)
        {
            Some(old) => *old = entry,
            None => entries.push(entry),
        }
    }

    /// Forgets plugin `id`.
    fn remove(&self, id: &str) {
        self.changed_ids_mut().remove(id);
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        entries.retain(|e| e.installed.id != id);
    }

    fn changed_ids_mut(&self) -> std::sync::RwLockWriteGuard<'_, BTreeSet<String>> {
        self.changed.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Folder of the plugin store; `None` when the settings stay in memory.
pub(crate) fn store_dir(options: &SharedOptions) -> Option<PathBuf> {
    options.settings_dir().map(|dir| dir.join(PLUGINS_DIR))
}

/// SHA-256 (lowercase hex) of a plugin: `plugin.json`, a `0x00` byte, `plugin.wasm`.
pub(crate) fn sha256(json: &[u8], wasm: &[u8]) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    ctx.update(json);
    ctx.update(&[0]);
    ctx.update(wasm);
    ctx.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a read of the store found for the settings rows.
struct Scan {
    entries: Vec<InstalledEntry>,
    /// Rows whose files changed: now `new` with no grants and the files' sha.
    changed: Vec<String>,
    /// Rows whose store folder is missing or damaged.
    missing: Vec<String>,
}

/// Reads the store folder of every row of `rows`; a row whose files no longer match
/// its sha becomes `new` with no grants and records the new sha.
fn scan(store: Option<&Path>, rows: &mut [InstalledPlugin]) -> Scan {
    let mut scan = Scan {
        entries: Vec::new(),
        changed: Vec::new(),
        missing: Vec::new(),
    };
    for row in rows {
        let dir = store.map(|s| s.join(&row.id));
        let Some((dir, (manifest, sha))) =
            dir.and_then(|d| read_entry(&d, &row.id).map(|read| (d, read)))
        else {
            scan.missing.push(row.id.clone());
            continue;
        };
        if sha != row.sha256 {
            row.sha256 = sha;
            row.version.clone_from(&manifest.version);
            row.status = PluginStatus::New;
            row.grants = PluginGrants::default();
            scan.changed.push(row.id.clone());
        }
        scan.entries.push(InstalledEntry {
            installed: row.clone(),
            manifest,
            dir,
        });
    }
    scan
}

/// The manifest and sha of the store folder `dir` of plugin `id`, if readable.
fn read_entry(dir: &Path, id: &str) -> Option<(PluginManifest, String)> {
    let json = fs::read(dir.join(PLUGIN_MANIFEST_FILE)).ok()?;
    let wasm = fs::read(dir.join(PLUGIN_MODULE_FILE)).ok()?;
    let manifest = parse_manifest(&json, PLUGIN_MANIFEST_FILE).ok()?;
    (manifest.id == id).then(|| (manifest, sha256(&json, &wasm)))
}

/// Startup hook, called by `EngineShared::new` before settings load. Synchronous: it
/// compiles nothing and never creates the wasmtime Engine. Reads the store for each
/// row of `user.plugins` (saving the settings when a row became `new`) and registers
/// the themes of the enabled plugins.
pub(crate) fn load(
    options: &SharedOptions,
    user: &mut UserSettings,
    themes: &ThemeRegistry,
) -> PluginRegistry {
    let scan = scan(store_dir(options).as_deref(), &mut user.plugins);
    if !scan.changed.is_empty()
        && let Some(path) = &options.settings_path
    {
        // A failed save keeps the change in memory; the next scan saves it again.
        let _ = save_settings(path, user);
    }
    for entry in &scan.entries {
        if entry.installed.status == PluginStatus::Enabled {
            register_themes(themes, entry);
        }
    }
    let registry = PluginRegistry::default();
    registry.set(scan.entries);
    registry.changed_ids_mut().extend(scan.changed);
    registry
}

fn save_settings(path: &Path, user: &UserSettings) -> Result<(), EngineError> {
    let bytes =
        serde_json::to_vec_pretty(user).map_err(|e| EngineError::Internal(e.to_string()))?;
    Ok(sendrook_workspace::write_atomic(path, &bytes)?)
}

/// Ids (`plugin:<id>:<slug of the name>`, a slug already used in the manifest gets
/// `-2`, `-3`, …) and contents of the themes of `manifest`.
pub(crate) fn plugin_themes(manifest: &PluginManifest) -> Vec<(String, &Value)> {
    let mut out: Vec<(String, &Value)> = Vec::new();
    for theme in &manifest.provides.themes {
        let name = theme
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let base = format!(
            "plugin:{}:{}",
            manifest.id,
            sendrook_workspace::slugify(name)
        );
        let mut id = base.clone();
        for n in 2.. {
            if !out.iter().any(|(used, _)| *used == id) {
                break;
            }
            id = format!("{base}-{n}");
        }
        out.push((id, theme));
    }
    out
}

/// Registers the themes of `entry` (checked at install).
pub(crate) fn register_themes(themes: &ThemeRegistry, entry: &InstalledEntry) {
    let source = ThemeSource::Plugin {
        plugin_id: entry.installed.id.clone(),
    };
    for (id, theme) in plugin_themes(&entry.manifest) {
        let bytes = serde_json::to_vec(theme).unwrap_or_default();
        // Install parsed each theme; a store edited since is `new` and not registered.
        let _ = themes.register_external_sync(&id, source.clone(), &bytes);
    }
}

/// Drops the registered themes of `manifest`.
pub(crate) fn unregister_themes(themes: &ThemeRegistry, manifest: &PluginManifest) {
    for (id, _) in plugin_themes(manifest) {
        themes.unregister_external_sync(&id);
    }
}

/// The permissions `manifest` asks for.
pub(crate) fn requested(manifest: &PluginManifest) -> PluginGrants {
    let p = &manifest.permissions;
    PluginGrants {
        network: p.network.is_some(),
        variables: p.variables.is_some(),
        secrets: p.secrets.is_some(),
    }
}

/// `entry` as the Extensions window shows it.
pub(crate) fn info(entry: &InstalledEntry) -> PluginInfo {
    let source = Path::new(&entry.installed.source);
    let file = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let home = std::env::home_dir();
    let source_display = match home.as_deref().map(|h| source.strip_prefix(h)) {
        Some(Ok(rest)) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(Ok(rest)) => format!("~/{}", rest.display()),
        _ => entry.installed.source.clone(),
    };
    PluginInfo {
        installed: entry.installed.clone(),
        manifest: entry.manifest.clone(),
        file,
        source_display,
        requested: requested(&entry.manifest),
        theme_ids: (plugin_themes(&entry.manifest).into_iter())
            .map(|(id, _)| id)
            .collect(),
    }
}

/// The catalog of `entries`: plugins by name (case-insensitive) then id, auth types
/// and sorted template functions of the enabled ones.
fn catalog(
    entries: &[InstalledEntry],
    limits: &PluginLimits,
    warnings: Vec<Diagnostic>,
) -> PluginCatalog {
    let mut sorted: Vec<&InstalledEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| {
        (a.manifest
            .name
            .to_lowercase()
            .cmp(&b.manifest.name.to_lowercase()))
        .then_with(|| a.manifest.id.cmp(&b.manifest.id))
    });
    let enabled =
        || (sorted.iter().copied()).filter(|e| e.installed.status == PluginStatus::Enabled);
    let auth_types = enabled()
        .flat_map(|e| {
            e.manifest.provides.auth.iter().map(|t| PluginAuthTypeInfo {
                plugin: e.manifest.id.clone(),
                plugin_name: e.manifest.name.clone(),
                auth_type: t.auth_type.clone(),
                label: t.label.clone(),
                fields: t.fields.clone(),
            })
        })
        .collect();
    let mut functions: Vec<String> = enabled()
        .flat_map(|e| e.manifest.provides.functions.iter().cloned())
        .collect();
    functions.sort();
    PluginCatalog {
        plugins: sorted.into_iter().map(info).collect(),
        auth_types,
        functions,
        limits: PluginLimitsInfo {
            timeout_ms: limits.timeout_ms,
            memory_bytes: limits.memory_bytes,
        },
        warnings,
    }
}

fn changed_warning(id: &str) -> Diagnostic {
    Diagnostic::new(
        "plugin.changed",
        format!("Plugin {id} changed on disk; review its permissions again."),
    )
    .arg("plugin", id)
}

fn missing_warning(id: &str) -> Diagnostic {
    Diagnostic::new(
        "plugin.missing",
        format!("The files of plugin {id} are missing or damaged."),
    )
    .arg("plugin", id)
}

/// Plugin log lines as kept: each cut at a character boundary to at most
/// [`LOG_LINE_LIMIT`] bytes, at most [`LOG_LINES_MAX`] lines.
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
