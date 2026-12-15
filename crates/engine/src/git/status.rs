//! Source control status of the open workspace and its refresh loop.

use std::sync::Arc;

use sendrook_model::GitStatus;

use super::GitState;
use crate::{Engine, EngineError};

impl Engine {
    /// Source control status of the open workspace: `repo` is `None` outside a
    /// repository, files and sidebar marks are relative to the workspace root.
    pub async fn git_status(&self) -> Result<GitStatus, EngineError> {
        todo!()
    }
}

impl GitState {
    /// Asks for the status to be read again and sent to subscribers when it changed.
    #[expect(dead_code)]
    pub(crate) fn request_refresh(self: &Arc<Self>) {}
}
