//! The plugin store: `<settings dir>/plugins/<id>/{plugin.json, plugin.wasm}`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{
    InstalledPlugin, PluginCatalog, PluginGrants, PluginInfo, PluginManifest, PluginPreview,
    PluginReplaces, PluginStatus,
};
use sendrook_plugin::{MANIFEST_LIMIT, MODULE_LIMIT};
use sendrook_workspace::WorkspaceError;

use super::{
    InstalledEntry, PLUGIN_MANIFEST_FILE, PLUGIN_MODULE_FILE, PluginError, catalog,
    changed_warning, embedded_manifest, info, missing_warning, parse_manifest, register_themes,
    requested, scan, sha256, store_dir, unregister_themes, validate_module,
};
use crate::themes::parse_theme;
use crate::{Engine, EngineError};

/// A plugin file or folder, read and checked on its own.
struct Candidate {
    manifest: PluginManifest,
    /// The manifest bytes stored as `plugin.json`.
    json: Vec<u8>,
    wasm: Vec<u8>,
    /// Last component of `source`.
    file: String,
    /// Canonical absolute path of the file or folder.
    source: String,
    sha256: String,
}

impl Engine {
    /// The catalog, read again from the store: a row whose files changed becomes `new`
    /// (saved), a row without readable files is left out with `plugin.missing`.
    pub(crate) async fn plugin_catalog(&self) -> Result<PluginCatalog, EngineError> {
        // Held from reading the rows to `registry.set`: an install or approval in
        // between would otherwise be overwritten by this older scan.
        let _ops = self.shared.plugins.ops.lock().await;
        let store = store_dir(&self.shared.options);
        let mut rows = self.shared.user_settings().plugins;
        let (scan, rows) = self
            .blocking(move || (scan(store.as_deref(), &mut rows), rows))
            .await?;
        let registry = &self.shared.plugins;
        if !scan.changed.is_empty() {
            self.shared.edit_recent(|u| {
                for row in &mut u.plugins {
                    if let Some(new) = rows.iter().find(|r| r.id == row.id) {
                        row.clone_from(new);
                    }
                }
            })?;
            for entry in registry.read().iter() {
                if scan.changed.contains(&entry.installed.id) {
                    unregister_themes(&self.shared.themes, &entry.manifest);
                }
            }
            registry
                .changed_ids_mut()
                .extend(scan.changed.iter().cloned());
        }
        for entry in registry.read().iter() {
            if scan.missing.contains(&entry.installed.id) {
                unregister_themes(&self.shared.themes, &entry.manifest);
            }
        }
        let changed = registry
            .changed
            .read()
            .map(|c| c.clone())
            .unwrap_or_default();
        let warnings = (scan.entries.iter())
            .filter(|e| {
                e.installed.status == PluginStatus::New && changed.contains(&e.installed.id)
            })
            .map(|e| changed_warning(&e.installed.id))
            .chain(scan.missing.iter().map(|id| missing_warning(id)))
            .collect();
        let catalog = catalog(&scan.entries, &self.shared.options.plugin_limits, warnings);
        registry.set(scan.entries);
        Ok(catalog)
    }

    /// The plugin at `path` checked against the installed ones, nothing written.
    pub(crate) async fn preview_plugin(&self, path: PathBuf) -> Result<PluginPreview, EngineError> {
        let c = self.blocking(move || read_candidate(&path)).await??;
        let replaces = self.check_installed(&c)?;
        Ok(PluginPreview {
            requested: requested(&c.manifest),
            manifest: c.manifest,
            file: c.file,
            sha256: c.sha256,
            replaces,
            warnings: Vec::new(),
        })
    }

    /// Installs the plugin at `path`: `new` with no grants, unless it replaces an
    /// installed version without widening its permissions (status kept, grants kept
    /// where still asked for).
    pub(crate) async fn install_plugin(
        &self,
        path: PathBuf,
        replace: bool,
    ) -> Result<PluginInfo, EngineError> {
        let store = store_dir(&self.shared.options).ok_or(EngineError::PluginNoStore)?;
        let c = self.blocking(move || read_candidate(&path)).await??;
        let _ops = self.shared.plugins.ops.lock().await;
        let id = c.manifest.id.clone();
        let old_row = (self.shared.user_settings().plugins.into_iter()).find(|r| r.id == id);
        if old_row.is_some() && !replace {
            return Err(EngineError::PluginExists { plugin: id });
        }
        let replaces = self.check_installed(&c)?;
        let asked = requested(&c.manifest);
        let (status, grants) = match (&old_row, &replaces) {
            (Some(row), Some(r)) if !r.widens => (row.status.clone(), within(row.grants, asked)),
            _ => (PluginStatus::New, PluginGrants::default()),
        };
        let dir = store.join(&id);
        let (json, wasm) = (c.json, c.wasm);
        let target = id.clone();
        self.blocking(move || write_store(&store, &target, &json, &wasm))
            .await??;
        let installed = InstalledPlugin {
            id: id.clone(),
            version: c.manifest.version.clone(),
            sha256: c.sha256,
            status,
            grants,
            source: c.source,
            installed_unix_ms: now_ms(),
        };
        self.shared
            .edit_recent(|u| match u.plugins.iter_mut().find(|r| r.id == id) {
                Some(row) => row.clone_from(&installed),
                None => u.plugins.push(installed.clone()),
            })?;
        let themes = &self.shared.themes;
        if let Some(old) = self.shared.plugins.installed(&id) {
            unregister_themes(themes, &old.manifest);
        }
        let entry = InstalledEntry {
            installed,
            manifest: c.manifest,
            dir,
        };
        if entry.installed.status == PluginStatus::Enabled {
            register_themes(themes, &entry);
        }
        let info = info(&entry);
        self.shared.plugins.put(entry);
        Ok(info)
    }

    /// `prefix_taken` / `function_taken` against the other installed plugins, then
    /// the installed version `c` would replace.
    fn check_installed(&self, c: &Candidate) -> Result<Option<PluginReplaces>, EngineError> {
        let id = &c.manifest.id;
        let entries = self.shared.plugins.read().clone();
        let others = || entries.iter().filter(|e| e.installed.id != *id);
        if let Some(vars) = &c.manifest.permissions.variables
            && let Some(other) = others().find(|e| {
                (e.manifest.permissions.variables.as_ref()).is_some_and(|v| v.prefix == vars.prefix)
            })
        {
            return Err(EngineError::PluginPrefixTaken {
                prefix: vars.prefix.clone(),
                plugin: other.installed.id.clone(),
            });
        }
        for name in &c.manifest.provides.functions {
            if let Some(other) = others().find(|e| e.manifest.provides.functions.contains(name)) {
                return Err(EngineError::PluginFunctionTaken {
                    name: name.clone(),
                    plugin: other.installed.id.clone(),
                });
            }
        }
        let rows = self.shared.user_settings().plugins;
        let Some(row) = rows.into_iter().find(|r| r.id == *id) else {
            return Ok(None);
        };
        let old = entries.iter().find(|e| e.installed.id == *id);
        Ok(Some(PluginReplaces {
            id: row.id,
            version: row.version,
            widens: old.is_none_or(|old| widens(&old.manifest, &c.manifest)),
        }))
    }
}

/// Whether `new` asks for more than `old`: a host not asked before (case-insensitive),
/// a variable prefix other than the old one, or secrets not asked before.
fn widens(old: &PluginManifest, new: &PluginManifest) -> bool {
    let (old, new) = (&old.permissions, &new.permissions);
    let hosts = |p: &sendrook_model::PluginPermissions| -> Vec<String> {
        (p.network.iter())
            .flat_map(|n| n.hosts.iter().map(|h| h.to_lowercase()))
            .collect()
    };
    let old_hosts = hosts(old);
    let new_host = hosts(new).iter().any(|h| !old_hosts.contains(h));
    let new_prefix = new
        .variables
        .as_ref()
        .is_some_and(|v| old.variables.as_ref().map(|o| &o.prefix) != Some(&v.prefix));
    let new_secrets = new.secrets.is_some() && old.secrets.is_none();
    new_host || new_prefix || new_secrets
}

/// `grants` limited to what is `asked` for.
pub(super) fn within(grants: PluginGrants, asked: PluginGrants) -> PluginGrants {
    PluginGrants {
        network: grants.network && asked.network,
        variables: grants.variables && asked.variables,
        secrets: grants.secrets && asked.secrets,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Reads and checks the plugin file (`.wasm`) or folder (`plugin.json` +
/// `plugin.wasm`) at `path`, in the order: links and non-regular files, sizes,
/// manifest source, manifest, module, themes.
fn read_candidate(path: &Path) -> Result<Candidate, EngineError> {
    let meta = fs::symlink_metadata(path).map_err(|e| io_err(path, e))?;
    if meta.file_type().is_symlink() {
        return Err(path_unsafe(path));
    }
    let (json, wasm, manifest_file) = if meta.is_dir() {
        let json_file = open_regular(&path.join(PLUGIN_MANIFEST_FILE))?;
        let wasm_file = open_regular(&path.join(PLUGIN_MODULE_FILE))?;
        let json = (json_file.map(|f| read_limited(f, PLUGIN_MANIFEST_FILE, MANIFEST_LIMIT)))
            .transpose()?;
        let wasm =
            (wasm_file.map(|f| read_limited(f, PLUGIN_MODULE_FILE, MODULE_LIMIT))).transpose()?;
        let (json, file) = match json {
            Some(json) => (json, PLUGIN_MANIFEST_FILE),
            None => {
                let section = match &wasm {
                    Some(wasm) => embedded_manifest(wasm).map_err(from_plugin)?,
                    None => None,
                };
                let section = section.ok_or_else(|| EngineError::PluginManifestMissing {
                    file: PLUGIN_MANIFEST_FILE.to_owned(),
                })?;
                (section, PLUGIN_MODULE_FILE)
            }
        };
        (json, wasm, file.to_owned())
    } else {
        let name = file_name(path);
        let file = open_regular(path)?
            .ok_or_else(|| io_err(path, io::Error::from(io::ErrorKind::NotFound)))?;
        let wasm = read_limited(file, &name, MODULE_LIMIT)?;
        let json = embedded_manifest(&wasm)
            .map_err(from_plugin)?
            .ok_or_else(|| EngineError::PluginManifestMissing { file: name.clone() })?;
        (json, Some(wasm), name)
    };
    let manifest = parse_manifest(&json, &manifest_file).map_err(from_plugin)?;
    let wasm = wasm.ok_or_else(|| EngineError::PluginInvalidModule {
        reason: format!("{PLUGIN_MODULE_FILE} is missing"),
    })?;
    validate_module(&wasm, &manifest).map_err(from_plugin)?;
    for (i, theme) in manifest.provides.themes.iter().enumerate() {
        let bytes = serde_json::to_vec(theme).unwrap_or_default();
        if parse_theme(&bytes).is_err() {
            return Err(EngineError::PluginManifestInvalid {
                file: manifest_file,
                reason: format!("provides.themes[{i}]"),
            });
        }
    }
    let source = dunce::canonicalize(path).map_err(|e| io_err(path, e))?;
    Ok(Candidate {
        sha256: sha256(&json, &wasm),
        file: file_name(&source),
        source: source.to_string_lossy().into_owned(),
        manifest,
        json,
        wasm,
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Opens `path` without following a link in its last component; `None` when it does
/// not exist, `plugin.path_unsafe` for a link or anything but a regular file.
fn open_regular(path: &Path) -> Result<Option<File>, EngineError> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    #[cfg(not(unix))]
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(path_unsafe(path));
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        #[cfg(unix)]
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Err(path_unsafe(path)),
        Err(e) => return Err(io_err(path, e)),
    };
    let meta = file.metadata().map_err(|e| io_err(path, e))?;
    if !meta.is_file() {
        return Err(path_unsafe(path));
    }
    Ok(Some(file))
}

/// The bytes of `file` (named `name`), at most `max`.
fn read_limited(file: File, name: &str, max: u64) -> Result<Vec<u8>, EngineError> {
    let too_large = |bytes| EngineError::PluginTooLarge {
        file: name.to_owned(),
        bytes,
        max,
    };
    let size = file.metadata().map_or(0, |m| m.len());
    if size > max {
        return Err(too_large(size));
    }
    let mut bytes = Vec::new();
    (file.take(max + 1))
        .read_to_end(&mut bytes)
        .map_err(|e| io_err(Path::new(name), e))?;
    if bytes.len() as u64 > max {
        return Err(too_large(bytes.len() as u64));
    }
    Ok(bytes)
}

/// Writes `<store>/.<id>.tmp/{plugin.json, plugin.wasm}`, then renames it to
/// `<store>/<id>` (the old folder moved aside first and dropped after).
fn write_store(store: &Path, id: &str, json: &[u8], wasm: &[u8]) -> Result<(), EngineError> {
    fs::create_dir_all(store).map_err(|e| io_err(store, e))?;
    let tmp = store.join(format!(".{id}.tmp"));
    let written = fill_tmp(&tmp, json, wasm);
    if written.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    written?;
    let target = store.join(id);
    if fs::symlink_metadata(&target).is_ok() {
        let old = store.join(format!(".{id}.old"));
        let _ = fs::remove_dir_all(&old);
        fs::rename(&target, &old).map_err(|e| io_err(&target, e))?;
        fs::rename(&tmp, &target).map_err(|e| io_err(&target, e))?;
        let _ = fs::remove_dir_all(&old);
    } else {
        fs::rename(&tmp, &target).map_err(|e| io_err(&target, e))?;
    }
    Ok(())
}

fn fill_tmp(tmp: &Path, json: &[u8], wasm: &[u8]) -> Result<(), EngineError> {
    if fs::symlink_metadata(tmp).is_ok() {
        fs::remove_dir_all(tmp).map_err(|e| io_err(tmp, e))?;
    }
    fs::create_dir(tmp).map_err(|e| io_err(tmp, e))?;
    for (name, bytes) in [(PLUGIN_MANIFEST_FILE, json), (PLUGIN_MODULE_FILE, wasm)] {
        let path = tmp.join(name);
        let mut file = File::create(&path).map_err(|e| io_err(&path, e))?;
        (file.write_all(bytes))
            .and_then(|()| file.sync_all())
            .map_err(|e| io_err(&path, e))?;
    }
    Ok(())
}

fn path_unsafe(path: &Path) -> EngineError {
    EngineError::PluginPathUnsafe {
        path: path.display().to_string(),
    }
}

pub(super) fn io_err(path: &Path, source: io::Error) -> EngineError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

/// A check error of the plugin crate as the engine reports it; the call errors
/// (failed, abi, timeout, …) never come from reading a plugin.
fn from_plugin(e: PluginError) -> EngineError {
    match e {
        PluginError::ManifestMissing { file } => EngineError::PluginManifestMissing { file },
        PluginError::ManifestInvalid { file, reason } => {
            EngineError::PluginManifestInvalid { file, reason }
        }
        PluginError::AbiUnsupported { abi } => EngineError::PluginAbiUnsupported { abi },
        PluginError::ExportMissing { export } => EngineError::PluginExportMissing { export },
        PluginError::ImportUnknown { import } => EngineError::PluginImportUnknown { import },
        PluginError::InvalidModule { reason } => EngineError::PluginInvalidModule { reason },
        PluginError::TooLarge { file, bytes, max } => {
            EngineError::PluginTooLarge { file, bytes, max }
        }
        other => EngineError::Internal(other.to_string()),
    }
}
