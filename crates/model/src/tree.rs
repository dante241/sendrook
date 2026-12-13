//! Workspace views and operation arguments exchanged with the UI.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Diagnostic, EnvironmentSnapshot, Extra, FileChangePolicy, Id, Request, RequestKind,
    WindowLocalState, WindowTab,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum NodeKind {
    Collection,
    Folder,
    Request,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TreeNode {
    pub id: Id,
    pub kind: NodeKind,
    pub name: String,
    /// Requests only.
    pub method: Option<String>,
    /// Requests only.
    pub url: Option<String>,
    /// Requests only.
    pub request_kind: Option<RequestKind>,
    pub children: Vec<TreeNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceTree {
    /// Absolute workspace directory.
    pub root: String,
    pub name: String,
    pub read_only: bool,
    /// Collections in order.
    pub nodes: Vec<TreeNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceSnapshot {
    pub tree: WorkspaceTree,
    pub warnings: Vec<Diagnostic>,
}

/// A request as the editor sees it: the unsaved draft if any, else the saved one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequestDraft {
    pub request: Request,
    pub dirty: bool,
    pub conflict: Option<ConflictKind>,
}

/// The versions of a request whose file changed on disk while its tab had unsaved
/// edits, for telling what each side changed and comparing them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequestConflict {
    /// Name of the request's file; `None` once the file is deleted.
    pub file: Option<String>,
    /// The request as read before the file changed, which both sides started from;
    /// `None` when there is no conflict.
    pub base: Option<Request>,
    /// The version on disk now; `None` when the file was deleted.
    pub disk: Option<Request>,
    /// The tab's unsaved version.
    pub mine: Request,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ConflictKind {
    ChangedOnDisk,
    DeletedOnDisk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ConflictChoice {
    KeepMine,
    TakeDisk,
}

/// Handle for undoing one delete.
pub type UndoId = u32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DeleteReceipt {
    pub undo: UndoId,
    pub tree: WorkspaceTree,
    /// E.g. `workspace.trash_unavailable` when the files were removed instead of trashed.
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EnvDeleteReceipt {
    pub snapshot: EnvironmentSnapshot,
    pub undo: UndoId,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ExampleDeleteReceipt {
    pub undo: UndoId,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum WorkspaceTemplate {
    Empty,
    Demo,
}

/// Node whose settings are read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SettingsTarget {
    Workspace,
    Item(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ParentRef {
    Workspace,
    Collection(Id),
    Folder(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum NewItem {
    Collection,
    Folder,
    Request,
}

/// Per-checkout UI state (`.sendrook/local.yaml`), never shared through git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct LocalState {
    /// Legacy single-window tabs; moved into `windows["main"]` by [`LocalState::migrate_legacy`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open_tabs: Vec<TabState>,
    /// Legacy single-window active tab; see `open_tabs`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<Id>,
    /// Omitted from `local.yaml` when no environment is selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_env: Option<Id>,
    /// Machine-only values of plain environment variables: env id → name → value.
    /// They win over the shared value when sending; secret rows never use them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env_values: BTreeMap<Id, BTreeMap<String, String>>,
    /// Tabs per window key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub windows: BTreeMap<String, WindowLocalState>,
    /// This checkout's [`FileChangePolicy`]; `None` = the user setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_change: Option<FileChangePolicy>,
    /// Changes on disk reload requests already in the model; `false` keeps their
    /// in-memory version while new and removed files still update the tree.
    #[serde(skip_serializing_if = "crate::is_true")]
    pub reload_on_change: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for LocalState {
    fn default() -> Self {
        LocalState {
            open_tabs: Vec::new(),
            active_tab: None,
            active_env: None,
            env_values: BTreeMap::new(),
            windows: BTreeMap::new(),
            file_change: None,
            reload_on_change: true,
            extra: Extra::default(),
        }
    }
}

impl LocalState {
    /// Moves the legacy `open_tabs`/`active_tab` into `windows["main"]` (tab id =
    /// request id) and clears them, so the next write no longer contains them.
    pub fn migrate_legacy(&mut self) {
        if self.open_tabs.is_empty() && self.active_tab.is_none() {
            return;
        }
        let main = self.windows.entry("main".to_string()).or_default();
        if main.tabs.is_empty() {
            main.tabs = self
                .open_tabs
                .iter()
                .map(|t| WindowTab {
                    tab_id: t.id.to_string(),
                    request_id: t.id,
                    pinned: t.pinned,
                    extra: Extra::new(),
                })
                .collect();
        }
        if main.active_tab.is_none() {
            main.active_tab = self.active_tab.map(|id| id.to_string());
        }
        self.open_tabs.clear();
        self.active_tab = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TabState {
    pub id: Id,
    pub pinned: bool,
}

/// Files of the open workspace changed on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceEvent {
    pub tree: WorkspaceTree,
    pub changed: Vec<Id>,
    pub removed: Vec<Id>,
    pub conflicts: Vec<(Id, ConflictKind)>,
    pub active_env: Option<Id>,
    pub vars_revision: u64,
}
