//! Branches, commits, diffs and conflict stages, read with `gix`.

use sendrook_model::{GitBranch, GitCommit, GitDiff};

use crate::{GitError, Repo};

/// The three stages of a conflicted file: `None` where a side has no such file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictBlobs {
    pub base: Option<Vec<u8>>,
    pub ours: Option<Vec<u8>>,
    pub theirs: Option<Vec<u8>>,
}

impl Repo {
    /// Local branches, each with its upstream distance.
    pub fn branches(&self) -> Result<Vec<GitBranch>, GitError> {
        todo!()
    }

    /// The last `limit` commits of `HEAD`; `mine` when the author email is `me`.
    #[expect(unused_variables)]
    pub fn log(&self, limit: usize, me: Option<&str>) -> Result<Vec<GitCommit>, GitError> {
        todo!()
    }

    /// Diff of `path` (relative to the workspace root): index against `HEAD` when
    /// `staged`, else work tree against index.
    #[expect(unused_variables)]
    pub fn diff(&self, path: &str, staged: bool) -> Result<GitDiff, GitError> {
        todo!()
    }

    /// Stages of `path` (relative to the workspace root) when it is conflicted.
    #[expect(unused_variables)]
    pub fn conflict(&self, path: &str) -> Result<Option<ConflictBlobs>, GitError> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
