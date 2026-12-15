//! A repository for a workspace that has none.

use crate::{Engine, EngineError};

impl Engine {
    /// `git init` in the workspace root and a first commit of its files.
    pub async fn git_init(&self) -> Result<(), EngineError> {
        todo!()
    }
}
