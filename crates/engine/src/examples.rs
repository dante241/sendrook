//! Saved response examples of a request.

use std::sync::Arc;

use sendrook_model::{ExampleSaved, ExampleSummary, Id, ResponseRef, ResponseView};

use crate::response::ResponseSnapshot;
use crate::{Engine, EngineError};

impl Engine {
    /// Saves the response `source` as an example of `request`; sensitive headers are
    /// dropped unless `keep_sensitive`.
    pub async fn example_save(
        &self,
        request: Id,
        source: ResponseRef,
        name: String,
        keep_sensitive: bool,
    ) -> Result<ExampleSaved, EngineError> {
        let _ = (request, source, name, keep_sensitive);
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn example_list(&self, request: Id) -> Result<Vec<ExampleSummary>, EngineError> {
        let _ = request;
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn example_rename(
        &self,
        id: Id,
        name: String,
    ) -> Result<ExampleSummary, EngineError> {
        let _ = (id, name);
        Err(EngineError::Internal("not implemented".into()))
    }

    pub async fn example_delete(&self, id: Id) -> Result<(), EngineError> {
        let _ = id;
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Shows example `id` as the response of view `view_id` (read with `response_text`).
    pub async fn example_open(&self, view_id: &str, id: Id) -> Result<ResponseView, EngineError> {
        let _ = (view_id, id);
        Err(EngineError::Internal("not implemented".into()))
    }

    #[allow(dead_code, reason = "called by resolve_source (T9)")]
    pub(crate) async fn example_snapshot(
        &self,
        id: Id,
    ) -> Result<Arc<ResponseSnapshot>, EngineError> {
        let _ = id;
        Err(EngineError::Internal("not implemented".into()))
    }
}
