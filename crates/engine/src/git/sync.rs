//! Fetch, pull and push with the upstream branch, cancellable by operation id.

use sendrook_model::{GitSyncKind, Id};

use crate::{Engine, EngineError};

impl Engine {
    /// Runs `kind` against the upstream as operation `op`.
    #[expect(unused_variables)]
    pub async fn git_sync(&self, kind: GitSyncKind, op: Id) -> Result<(), EngineError> {
        todo!()
    }

    /// Cancels sync `op`; `false` when none runs under that id.
    #[expect(unused_variables)]
    pub fn git_cancel(&self, op: Id) -> bool {
        todo!()
    }
}
