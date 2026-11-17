//! Variables of a send: prompts, the editor's variable context, `.env` files and
//! dynamic values.

use std::path::Path;
use std::sync::Arc;

use sendrook_model::{Id, PromptField, SendContext, VariableContext, Variables};
use sendrook_template::DynamicVar;

use crate::{Engine, EngineError};

/// Produces the value of a dynamic variable (`$uuid`, `$timestamp`, `$randomInt`).
pub type DynamicSource = Arc<dyn Fn(DynamicVar) -> String + Send + Sync>;

pub(crate) fn not_implemented() -> EngineError {
    EngineError::Internal("not implemented".to_owned())
}

/// Reads the `KEY=value` pairs of a `.env` file.
pub fn read_env_file(_path: &Path) -> Result<Variables, EngineError> {
    Err(not_implemented())
}

impl Engine {
    /// Prompt variables of `id` (and of the requests it depends on) that `ctx` does
    /// not answer.
    pub async fn missing_prompts(
        &self,
        _id: Id,
        _ctx: &SendContext,
    ) -> Result<Vec<PromptField>, EngineError> {
        Ok(vec![])
    }

    pub async fn variable_context(&self, _id: Id) -> Result<VariableContext, EngineError> {
        Err(not_implemented())
    }
}
