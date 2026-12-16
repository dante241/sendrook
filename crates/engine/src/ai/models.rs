//! Model lists of a provider and the connection test.

use sendrook_model::{AiConnection, AiModels, AiProvider};

use crate::{Engine, EngineError};

impl Engine {
    /// Models listed by `provider` next to the configured ones; a failed listing is a
    /// warning (`ai.models_unavailable`), never an error. Settings are not written.
    pub async fn ai_models(&self, provider: AiProvider) -> Result<AiModels, EngineError> {
        todo!()
    }

    /// One minimal chat request to `provider` with its default model, no workspace data.
    pub async fn ai_test_connection(
        &self,
        provider: AiProvider,
    ) -> Result<AiConnection, EngineError> {
        todo!()
    }
}
