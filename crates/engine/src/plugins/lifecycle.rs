//! Preview, install, approval, enabling and removal of plugins.

use std::path::PathBuf;

use sendrook_model::{PluginCatalog, PluginGrants, PluginInfo, PluginPreview, PluginRemoved};

use crate::{Engine, EngineError};

impl Engine {
    /// Installed plugins and what the enabled ones provide.
    pub async fn plugins(&self) -> Result<PluginCatalog, EngineError> {
        todo!("plugin catalog (M11B T7)")
    }

    /// Checks the plugin file or folder at `path` without installing it.
    pub async fn plugin_preview(&self, path: PathBuf) -> Result<PluginPreview, EngineError> {
        todo!("plugin preview of {} (M11B T7)", path.display())
    }

    /// Installs the plugin at `path` as `new`; `replace` overwrites the same id.
    pub async fn plugin_install(
        &self,
        path: PathBuf,
        replace: bool,
    ) -> Result<PluginInfo, EngineError> {
        todo!("plugin install of {} ({replace}) (M11B T7)", path.display())
    }

    /// Enables plugin `id` with `grants` (each limited to what it asks for).
    pub async fn plugin_approve(
        &self,
        id: &str,
        grants: PluginGrants,
    ) -> Result<PluginInfo, EngineError> {
        todo!("plugin approve {id} {grants:?} (M11B T8)")
    }

    pub async fn plugin_set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<PluginInfo, EngineError> {
        todo!("plugin {id} enabled {enabled} (M11B T8)")
    }

    pub async fn plugin_set_grants(
        &self,
        id: &str,
        grants: PluginGrants,
    ) -> Result<PluginInfo, EngineError> {
        todo!("plugin {id} grants {grants:?} (M11B T8)")
    }

    /// Moves plugin `id` to the trash and forgets it.
    pub async fn plugin_remove(&self, id: &str) -> Result<PluginRemoved, EngineError> {
        todo!("plugin remove {id} (M11B T8)")
    }
}
