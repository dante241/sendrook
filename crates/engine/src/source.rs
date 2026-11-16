//! Resolves a [`ResponseRef`] (a tab's live response, a snapshot or an example) to the
//! response snapshot that filter, diff and example save read.

use std::sync::Arc;

use sendrook_model::ResponseRef;

use crate::response::ResponseSnapshot;
use crate::{Engine, EngineError};

impl Engine {
    #[allow(
        dead_code,
        reason = "called by filter, diff and example save (T10, T12)"
    )]
    pub(crate) async fn resolve_source(
        &self,
        source: &ResponseRef,
    ) -> Result<Arc<ResponseSnapshot>, EngineError> {
        let _ = source;
        Err(EngineError::Internal("not implemented".into()))
    }
}
