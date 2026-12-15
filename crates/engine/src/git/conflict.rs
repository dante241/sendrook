//! Merge conflicts: the two sides of a file, their resolution and aborting the merge.

use sendrook_model::{GitConflict, GitResolution};

use crate::{Engine, EngineError};

impl Engine {
    /// Base, ours and theirs of conflicted `path` (relative to the workspace root).
    #[expect(unused_variables)]
    pub async fn git_conflict(&self, path: String) -> Result<GitConflict, EngineError> {
        todo!()
    }

    /// Resolves conflicted `path` as `resolution` says and marks it resolved.
    #[expect(unused_variables)]
    pub async fn git_resolve(
        &self,
        path: String,
        resolution: GitResolution,
    ) -> Result<(), EngineError> {
        todo!()
    }

    /// Aborts the merge in progress.
    pub async fn git_merge_abort(&self) -> Result<(), EngineError> {
        todo!()
    }
}
