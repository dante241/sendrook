//! What goes on the wire for each provider kind, and how replies are read: endpoint,
//! JSON body, headers, model list, SSE / NDJSON chunks and HTTP status errors. Pure:
//! no IO, no engine.

use std::collections::BTreeMap;

use sendrook_model::{AiAuthScheme, AiProvider};

use crate::EngineError;

/// One decoded piece of a reply stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiChunk {
    Delta(String),
    Done,
    ProviderError { message: String },
}

/// Chat URL of kind `p`: `base` (the kind's default when `None`) + the kind's path.
pub fn endpoint(p: AiProvider, base: Option<&str>) -> String {
    todo!()
}

/// Model list URL of kind `p`.
pub fn models_endpoint(p: AiProvider, base: Option<&str>) -> String {
    todo!()
}

/// JSON request body of kind `p`, keys in wire order.
pub fn body(p: AiProvider, model: &str, system: &str, user: &str, max_tokens: u32) -> String {
    todo!()
}

/// Request headers of kind `p` in wire order; `key` is the API key when the kind
/// takes one.
pub fn headers(
    p: AiProvider,
    key: Option<&str>,
    scheme: AiAuthScheme,
    custom: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    todo!()
}

/// A custom gateway header must be an HTTP token that carries no credential and
/// does not replace a header the wire sets (`ai.header_invalid`).
pub fn check_header_name(name: &str) -> Result<(), EngineError> {
    todo!()
}

/// Model names of a model list body of kind `p`; `None` when it is not one.
pub fn parse_models(p: AiProvider, body: &[u8]) -> Option<Vec<String>> {
    todo!()
}

/// The chunk of one SSE event of kind `p`; `None` for events that carry none.
pub fn decode_sse(p: AiProvider, event: &str, data: &str) -> Option<AiChunk> {
    todo!()
}

/// The chunk of one Ollama NDJSON line.
pub fn decode_ndjson(line: &str) -> Option<AiChunk> {
    todo!()
}

/// The error of a non-2xx answer of kind `p`; `key` never appears in it.
pub fn status_error(
    p: AiProvider,
    status: u16,
    retry_after: Option<&str>,
    body: &[u8],
    model: &str,
    key: Option<&str>,
) -> EngineError {
    todo!()
}

/// Splits a byte stream into NDJSON lines, a line cut across chunks included.
#[derive(Debug, Default)]
pub struct NdjsonSplitter {
    #[expect(dead_code, reason = "skeleton: the line cut across chunks")]
    pending: Vec<u8>,
}

impl NdjsonSplitter {
    /// The complete lines `bytes` ends; `Err` when a line exceeds
    /// [`crate::AI_NDJSON_LINE_LIMIT`].
    #[expect(clippy::result_unit_err, reason = "the contract's signature")]
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, ()> {
        todo!()
    }

    /// The last line when the stream ends without `\n`.
    pub fn finish(self) -> Option<String> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
