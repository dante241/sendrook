//! Resolves a [`ResponseRef`] (a tab's live response, a snapshot or an example) to the
//! response snapshot that filter, diff and example save read.

use std::sync::Arc;

use sendrook_model::ResponseRef;

use crate::response::ResponseSnapshot;
use crate::{Engine, EngineError};

impl Engine {
    /// A snapshot id is looked up among the tabs' current and previous responses
    /// (`response.snapshot_missing` when released); an example is loaded from the workspace.
    #[allow(
        dead_code,
        reason = "called by filter, diff and example save (T10, T12)"
    )]
    pub(crate) async fn resolve_source(
        &self,
        source: &ResponseRef,
    ) -> Result<Arc<ResponseSnapshot>, EngineError> {
        match *source {
            ResponseRef::Snapshot { id } => self.responses.snapshot(id),
            ResponseRef::Example { id } => self.example_snapshot(id).await,
        }
    }
}
