//! Resolves a [`ResponseRef`] (a tab's live response, a snapshot, an example or a
//! history entry) to the response snapshot that filter, diff and example save read.

use std::sync::Arc;

use sendrook_model::{Id, ResponseRef};

use crate::response::ResponseSnapshot;
use crate::{Engine, EngineError};

impl Engine {
    /// A snapshot id is looked up among the tabs' current and previous responses
    /// (`response.snapshot_missing` when released); an example is loaded from the
    /// workspace; a history entry from the history (`response.history_missing` when
    /// deleted or without a response).
    pub(crate) async fn resolve_source(
        &self,
        source: &ResponseRef,
    ) -> Result<Arc<ResponseSnapshot>, EngineError> {
        match *source {
            ResponseRef::Snapshot { id } => self.responses.snapshot(id),
            ResponseRef::Example { id } => self.example_snapshot(id).await,
            ResponseRef::History { id } => self.history_snapshot(id).await,
        }
    }

    async fn history_snapshot(&self, id: Id) -> Result<Arc<ResponseSnapshot>, EngineError> {
        let (entry, body) = self
            .stored_entry(id)
            .await?
            .ok_or(EngineError::ResponseHistoryMissing { id })?;
        let (snapshot, _) = Engine::stored_snapshot(&entry, body)?
            .ok_or(EngineError::ResponseHistoryMissing { id })?;
        Ok(Arc::new(snapshot))
    }
}
