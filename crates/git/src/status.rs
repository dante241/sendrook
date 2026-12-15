//! What changed in the work tree and where the branch stands.

use sendrook_model::{GitFile, GitRepo};

use crate::{GitError, Repo};

impl Repo {
    /// The branch, `HEAD`, upstream distance and merge in progress, and every changed
    /// file under the workspace root (paths relative to it, sorted); `GitFile.item`
    /// is always `None`.
    pub fn status(&self) -> Result<(GitRepo, Vec<GitFile>), GitError> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
