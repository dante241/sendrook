//! Preview, install, approval, enabling and removal of plugins.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use sendrook_model::{
    Diagnostic, InstalledPlugin, PluginCatalog, PluginGrants, PluginInfo, PluginPreview,
    PluginRemoved, PluginStatus,
};

use super::store::{io_err, within};
use super::{info, plugin_themes, register_themes, requested, store_dir, unregister_themes};
use crate::{Engine, EngineError, TrashBin};

impl Engine {
    /// Installed plugins and what the enabled ones provide.
    pub async fn plugins(&self) -> Result<PluginCatalog, EngineError> {
        self.plugin_catalog().await
    }

    /// Checks the plugin file or folder at `path` without installing it.
    pub async fn plugin_preview(&self, path: PathBuf) -> Result<PluginPreview, EngineError> {
        self.preview_plugin(path).await
    }

    /// Installs the plugin at `path` as `new`; `replace` overwrites the same id.
    pub async fn plugin_install(
        &self,
        path: PathBuf,
        replace: bool,
    ) -> Result<PluginInfo, EngineError> {
        self.install_plugin(path, replace).await
    }

    /// Enables plugin `id` with `grants` (each limited to what it asks for), from any
    /// status.
    pub async fn plugin_approve(
        &self,
        id: &str,
        grants: PluginGrants,
    ) -> Result<PluginInfo, EngineError> {
        let _ops = self.shared.plugins.ops.lock().await;
        self.update_plugin(id, |row, asked| {
            row.status = PluginStatus::Enabled;
            row.grants = within(grants, asked);
            Ok(())
        })
    }

    /// Enables or disables plugin `id`, grants kept; a `new` plugin needs approval
    /// first, and disabling it (Don't Enable) leaves it `disabled` with no grants.
    pub async fn plugin_set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<PluginInfo, EngineError> {
        let _ops = self.shared.plugins.ops.lock().await;
        self.update_plugin(id, |row, _| {
            match (row.status.clone(), enabled) {
                (PluginStatus::New, true) => {
                    return Err(EngineError::PluginApprovalRequired {
                        plugin: row.id.clone(),
                    });
                }
                // Don't Enable: a declined plugin is disabled with no grants, so turning
                // it on later runs it without permissions (only a reinstall asks again).
                (PluginStatus::New, false) => {
                    row.status = PluginStatus::Disabled;
                    row.grants = PluginGrants::default();
                }
                (_, true) => row.status = PluginStatus::Enabled,
                (_, false) => row.status = PluginStatus::Disabled,
            }
            Ok(())
        })
    }

    /// Changes the grants of plugin `id` (each limited to what it asks for), status
    /// kept.
    pub async fn plugin_set_grants(
        &self,
        id: &str,
        grants: PluginGrants,
    ) -> Result<PluginInfo, EngineError> {
        let _ops = self.shared.plugins.ops.lock().await;
        self.update_plugin(id, |row, asked| {
            row.grants = within(grants, asked);
            Ok(())
        })
    }

    /// Moves plugin `id` to the trash and forgets it; its folder already gone only
    /// drops the settings row. A theme of it in use is unselected and the new settings
    /// are returned.
    pub async fn plugin_remove(&self, id: &str) -> Result<PluginRemoved, EngineError> {
        let _ops = self.shared.plugins.ops.lock().await;
        let not_installed = || EngineError::PluginNotInstalled {
            plugin: id.to_owned(),
        };
        if !self
            .shared
            .user_settings()
            .plugins
            .iter()
            .any(|r| r.id == id)
        {
            return Err(not_installed());
        }
        let entry = self.shared.plugins.installed(id);
        let warnings = match store_dir(&self.shared.options).map(|s| s.join(id)) {
            Some(dir) if dir.exists() => {
                let bin = self
                    .shared
                    .trash
                    .read()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                self.blocking(move || trash_dir(&dir, bin.as_deref()))
                    .await??
            }
            _ => Vec::new(),
        };
        let theme_ids: Vec<String> = entry
            .as_ref()
            .map(|e| {
                plugin_themes(&e.manifest)
                    .into_iter()
                    .map(|(t, _)| t)
                    .collect()
            })
            .unwrap_or_default();
        let in_use =
            (self.shared.user_settings().color_theme).is_some_and(|t| theme_ids.contains(&t));
        let snapshot = self.shared.edit_recent(|u| {
            u.plugins.retain(|r| r.id != id);
            if in_use {
                u.color_theme = None;
            }
        })?;
        if let Some(entry) = &entry {
            unregister_themes(&self.shared.themes, &entry.manifest);
        }
        self.shared.plugins.remove(id);
        Ok(PluginRemoved {
            warnings,
            settings: in_use.then_some(snapshot),
        })
    }

    /// Applies `change` (given the row and what the manifest asks for) to the
    /// settings row of installed plugin `id`, then registers its themes when enabled
    /// and drops them otherwise.
    fn update_plugin(
        &self,
        id: &str,
        change: impl FnOnce(&mut InstalledPlugin, PluginGrants) -> Result<(), EngineError>,
    ) -> Result<PluginInfo, EngineError> {
        let mut entry =
            self.shared
                .plugins
                .installed(id)
                .ok_or_else(|| EngineError::PluginNotInstalled {
                    plugin: id.to_owned(),
                })?;
        change(&mut entry.installed, requested(&entry.manifest))?;
        let row = entry.installed.clone();
        self.shared.edit_recent(|u| {
            if let Some(old) = u.plugins.iter_mut().find(|r| r.id == row.id) {
                *old = row;
            }
        })?;
        let themes = &self.shared.themes;
        if entry.installed.status == PluginStatus::Enabled {
            register_themes(themes, &entry);
        } else {
            unregister_themes(themes, &entry.manifest);
        }
        let info = info(&entry);
        self.shared.plugins.put(entry);
        Ok(info)
    }
}

/// Moves `dir` to `bin`; with no bin (or a failing one) deletes it and warns
/// `workspace.trash_unavailable`.
fn trash_dir(dir: &Path, bin: Option<&dyn TrashBin>) -> Result<Vec<Diagnostic>, EngineError> {
    let cause = match bin.map(|b| b.trash(&[dir.to_path_buf()])) {
        Some(Ok(())) => return Ok(Vec::new()),
        Some(Err(e)) => e.to_string(),
        None => "no Trash".to_owned(),
    };
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(dir, e)),
        _ => {}
    }
    Ok(vec![
        Diagnostic::new(
            "workspace.trash_unavailable",
            format!(
                "{}: the Trash is unavailable ({cause}); the file was deleted",
                dir.display()
            ),
        )
        .arg("path", dir.display().to_string()),
    ])
}
