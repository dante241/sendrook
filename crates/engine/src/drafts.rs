//! Unsaved edits, kept outside the workspace model until saved.

use sendrook_model::{ConflictChoice, Id, RequestDraft, RequestEdit};

use crate::{Engine, EngineError};

/// Unsaved request edits of the session.
#[derive(Debug, Default)]
pub(crate) struct Drafts {}

impl Engine {
    /// The draft of `id` if any, else the saved request.
    pub async fn request(&self, _id: Id) -> Result<RequestDraft, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn edit_request(
        &self,
        _id: Id,
        _edit: RequestEdit,
    ) -> Result<RequestDraft, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn save_request(&self, _id: Id) -> Result<RequestDraft, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn discard_draft(&self, _id: Id) -> Result<RequestDraft, EngineError> {
        Err(EngineError::Unimplemented)
    }

    pub async fn resolve_conflict(
        &self,
        _id: Id,
        _choice: ConflictChoice,
    ) -> Result<RequestDraft, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Ids of requests with unsaved edits.
    pub async fn dirty_requests(&self) -> Vec<Id> {
        Vec::new()
    }
}
