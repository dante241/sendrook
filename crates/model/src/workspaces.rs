//! Recent workspaces as the workspace manager shows them.

use serde::{Deserialize, Serialize};

use crate::{EnvColor, FileChangePolicy, HistoryStats, Id, RequestSettings};

/// One recent workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceEntry {
    pub path: String,
    /// From `sendrook.yaml`; the folder name when it is missing.
    pub name: String,
    /// The folder or its `sendrook.yaml` is gone.
    pub missing: bool,
    /// Shown in at least one window.
    pub open: bool,
}

/// Details of one workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceInfo {
    pub path: String,
    pub name: String,
    pub format_version: u32,
    /// Requests in every collection and folder.
    pub request_count: u32,
    pub environments: Vec<WorkspaceEnv>,
    pub default_env: Option<Id>,
    /// Workspace-level request settings.
    pub settings: RequestSettings,
    /// This checkout's choice (`local.yaml`); `None` = the user setting.
    pub file_change: Option<FileChangePolicy>,
    /// This checkout reloads open requests changed on disk (`local.yaml`, default `true`).
    pub reload_on_change: bool,
    pub open: bool,
    /// Size of its request history; `None` when history is off.
    pub history: Option<HistoryStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceEnv {
    pub id: Id,
    pub name: String,
    pub color: Option<EnvColor>,
}
