//! The context of a question: the request, its response and, on request, the body and
//! the error, every secret masked.

use sendrook_model::AiAsk;

use crate::{Engine, EngineError};

/// The masked context text of `ask` and how many values were masked.
#[expect(dead_code, reason = "skeleton: called by prepare")]
pub(crate) async fn build(engine: &Engine, ask: &AiAsk) -> Result<(String, u32), EngineError> {
    todo!()
}

/// `text` with every leak pattern match replaced by `***`, and the count replaced.
#[expect(dead_code, reason = "skeleton: called by build")]
pub(crate) fn mask_leaks(text: &str) -> (String, u32) {
    todo!()
}

#[cfg(test)]
mod tests;
