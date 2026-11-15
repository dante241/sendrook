//! Workspace views and operation arguments exchanged with the UI.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Extra, Id, Request};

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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct LocalState {
    pub open_tabs: Vec<TabState>,
    pub active_tab: Option<Id>,
    pub active_env: Option<Id>,
    #[serde(flatten)]
    pub extra: Extra,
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
}
