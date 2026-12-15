//! Source control view of a workspace folder: what changed, branches, recent
//! commits, a file's diff and a request's merge conflict. Sent to the UI only,
//! never written to workspace files; every `Option` and `Vec` is always written.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Id, Request};

/// How many commits the commit list shows.
pub const GIT_LOG_LIMIT: u32 = 20;

/// How a changed file differs from the last commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GitFileState {
    New,
    Modified,
    Deleted,
    Renamed,
    Conflicted,
}

/// What the sidebar shows on a node whose files changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GitMark {
    New,
    Modified,
    Conflicted,
}

/// One side of a merge: `Ours` is the local branch, `Theirs` the one merged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GitSide {
    Ours,
    Theirs,
}

/// Exchange with the upstream branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GitSyncKind {
    Fetch,
    Pull,
    Push,
}

/// A changed file. `path` and `from` (the old path of a rename) are relative to the
/// workspace root with `/`. `staged`: the index differs from `HEAD`; `unstaged`: the
/// file differs from the index or is untracked. A conflicted file is unstaged only.
/// `item` is the sidebar node of the file: the request (the parent request of an
/// example), or the folder or collection of `_folder.yaml` / `_collection.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitFile {
    pub path: String,
    pub from: Option<String>,
    pub state: GitFileState,
    pub staged: bool,
    pub unstaged: bool,
    pub item: Option<Id>,
}

/// The mark of sidebar node `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitItemMark {
    pub id: Id,
    pub mark: GitMark,
}

/// A merge in progress. `theirs` is the upstream branch name when the merged commit
/// is its tip, else the short sha; `remote` the part of the upstream before `/`;
/// `commits` how many merged commits `HEAD` does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitMerge {
    pub theirs: String,
    pub remote: Option<String>,
    pub commits: u32,
}

/// The repository around the workspace. `branch` is `None` on a detached `HEAD`;
/// `head` is the 7-character sha, `None` before the first commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitRepo {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub merging: Option<GitMerge>,
}

/// Source control state of the open workspace. `available`: the Git command line
/// runs; `repo` is `None` outside a repository. `files` are sorted by path, `items`
/// by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitStatus {
    pub available: bool,
    pub repo: Option<GitRepo>,
    pub files: Vec<GitFile>,
    pub items: Vec<GitItemMark>,
}

/// A local branch and how far it is from its upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitBranch {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// A commit of the commit list; `mine` when its author email is the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitCommit {
    pub id: String,
    pub short: String,
    pub summary: String,
    pub author: String,
    pub mine: bool,
    pub time_ms: i64,
}

/// Unified diff of a file, of the index (`staged`) or of the work tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitDiff {
    pub path: String,
    pub staged: bool,
    pub binary: bool,
    pub text: String,
}

/// A request field the two sides of a merge set differently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitConflictField {
    pub key: String,
    pub ours: Option<String>,
    pub theirs: Option<String>,
}

/// A conflicted file. `base`, `ours` and `theirs` are set for a request file each
/// side of which parses; `fields` are where `ours` and `theirs` differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitConflict {
    pub path: String,
    pub item: Option<Id>,
    pub base: Option<Request>,
    pub ours: Option<Request>,
    pub theirs: Option<Request>,
    pub fields: Vec<GitConflictField>,
    pub ours_text: Option<String>,
    pub theirs_text: Option<String>,
}

/// How a conflicted file is resolved: one side whole, or a side per field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GitResolution {
    Ours,
    Theirs,
    Fields { keep: BTreeMap<String, GitSide> },
}

#[cfg(test)]
mod tests;
