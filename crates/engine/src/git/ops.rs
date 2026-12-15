//! Local Git operations: stage, commit, branches, the commit list and diffs.

use sendrook_model::{GitBranch, GitCommit, GitDiff};

use crate::{Engine, EngineError};

impl Engine {
    /// Local branches of the repository.
    pub async fn git_branches(&self) -> Result<Vec<GitBranch>, EngineError> {
        todo!()
    }

    /// The last `limit` commits (at most `GIT_LOG_LIMIT`).
    #[expect(unused_variables)]
    pub async fn git_log(&self, limit: u32) -> Result<Vec<GitCommit>, EngineError> {
        todo!()
    }

    /// Diff of `path` (relative to the workspace root), staged or not.
    #[expect(unused_variables)]
    pub async fn git_diff(&self, path: String, staged: bool) -> Result<GitDiff, EngineError> {
        todo!()
    }

    /// Stages `paths` (relative to the workspace root).
    #[expect(unused_variables)]
    pub async fn git_stage(&self, paths: Vec<String>) -> Result<(), EngineError> {
        todo!()
    }

    /// Unstages `paths` (relative to the workspace root).
    #[expect(unused_variables)]
    pub async fn git_unstage(&self, paths: Vec<String>) -> Result<(), EngineError> {
        todo!()
    }

    /// Commits the staged changes with `message`.
    #[expect(unused_variables)]
    pub async fn git_commit(&self, message: String) -> Result<GitCommit, EngineError> {
        todo!()
    }

    /// Switches to `branch`, creating it when `create`.
    #[expect(unused_variables)]
    pub async fn git_switch(&self, branch: String, create: bool) -> Result<(), EngineError> {
        todo!()
    }
}
