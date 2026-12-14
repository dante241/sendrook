//! OpenAPI spec design: lint results, spec files, docs preview and collection sync.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Id, UndoId, WorkspaceTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum SpecSeverity {
    Error,
    Warning,
    Hint,
}

/// One lint finding. `path` = unescaped JSON pointer segments; positions are 1-based,
/// `column` counts Unicode chars; `end_*` is right after the key token; `message` is
/// the English fallback for CLI and logs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecProblem {
    pub rule: String,
    pub code: String,
    pub severity: SpecSeverity,
    pub path: Vec<String>,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub args: BTreeMap<String, String>,
    pub message: String,
}

/// Lint of one spec text; `problems` sorted by (`line`, `column`, `rule`), `version` the
/// `openapi`/`swagger` value when present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecLint {
    pub version: Option<String>,
    pub paths: u32,
    pub operations: u32,
    pub errors: u32,
    pub warnings: u32,
    pub hints: u32,
    pub problems: Vec<SpecProblem>,
}

/// A spec file of the workspace as the sidebar lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecEntry {
    pub path: String,
    pub name: String,
    pub version: Option<String>,
    pub errors: u32,
    pub warnings: u32,
    pub revision: String,
    pub collections: Vec<SpecLink>,
}

/// A collection linked to a spec; `stale` when the spec changed since its last sync.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecLink {
    pub collection: Id,
    pub name: String,
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecText {
    pub path: String,
    pub text: String,
    pub revision: String,
}

/// A spec file changed on disk; `revision` is `None` when it was removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecChanged {
    pub path: String,
    pub revision: Option<String>,
}

/// Docs preview of a spec.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecDoc {
    pub title: String,
    pub version: String,
    pub description: String,
    pub servers: Vec<DocServer>,
    pub tags: Vec<DocTag>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocServer {
    pub url: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocTag {
    pub name: String,
    pub description: String,
    pub operations: Vec<DocOperation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocOperation {
    pub key: String,
    pub method: String,
    pub path: String,
    pub summary: String,
    pub description: String,
    pub operation_id: String,
    pub deprecated: bool,
    pub line: u32,
    pub params: Vec<DocParam>,
    pub body: Option<DocBody>,
    pub responses: Vec<DocResponse>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocParam {
    pub name: String,
    pub location: String,
    pub required: bool,
    pub schema: String,
    pub description: String,
}

/// `example` is pretty JSON (2 spaces), empty when there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocBody {
    pub media: String,
    pub example: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DocResponse {
    pub status: String,
    pub description: String,
    pub media: String,
    pub example: String,
}

/// A field group kept in sync with the spec; declaration order is the canonical order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum SyncGroup {
    Name,
    Url,
    Params,
    Headers,
    Body,
    Auth,
    Description,
    BaseUrl,
}

/// Preview of a sync from a spec into a collection (`collection: None` = a new one).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncPlan {
    pub id: Id,
    pub spec: String,
    pub spec_revision: String,
    pub collection: Option<Id>,
    pub collection_name: String,
    pub added: Vec<SyncAdd>,
    pub updated: Vec<SyncUpdate>,
    pub conflicts: Vec<SyncConflict>,
    pub moved: Vec<SyncMove>,
    pub orphaned: Vec<SyncOrphan>,
    pub unchanged: u32,
    pub relink: bool,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncAdd {
    pub key: String,
    pub operation: String,
    pub name: String,
    pub folder: Option<String>,
}

/// `request: None` = the collection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncUpdate {
    pub key: String,
    pub request: Option<Id>,
    pub name: String,
    pub groups: Vec<SyncGroup>,
}

/// `ours`/`theirs` are previews of at most 200 chars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncConflict {
    pub key: String,
    pub request: Option<Id>,
    pub name: String,
    pub group: SyncGroup,
    pub ours: String,
    pub theirs: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncMove {
    pub key: String,
    pub request: Id,
    pub name: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncOrphan {
    pub key: String,
    pub request: Id,
    pub name: String,
    pub operation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncReport {
    pub collection: Id,
    pub created: Vec<Id>,
    pub updated: Vec<Id>,
    pub deleted: Vec<Id>,
    pub undo: UndoId,
    pub delete_undo: Option<UndoId>,
    pub tree: WorkspaceTree,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SyncUndone {
    pub tree: WorkspaceTree,
    pub warnings: Vec<Diagnostic>,
}

/// What an API Design window opens with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ApiDesignOpen {
    pub spec: Option<String>,
}
