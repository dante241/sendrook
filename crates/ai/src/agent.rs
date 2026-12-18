//! The agent: multi-round conversations kept in memory, per engine and window
//! label, whose provider replies may call the MCP tools.
#![expect(unused_variables, reason = "skeleton: bodies land in later tasks")]

use sendrook_engine::{Engine, EngineError};
use sendrook_model::AiPreview;

use crate::AiService;

/// Conversations kept per engine and window label; the oldest goes first.
pub const AI_CONVERSATIONS_MAX: usize = 4;
/// Provider rounds one question may use.
pub const AI_AGENT_ROUNDS_MAX: u8 = 8;
/// Tool calls run from one provider reply.
pub const AI_TOOL_CALLS_MAX: usize = 4;
/// Bytes of the arguments of one tool call.
pub const AI_TOOL_ARGS_LIMIT: usize = 65_536;
/// Bytes of one tool result sent back to the provider.
pub const AI_TOOL_RESULT_LIMIT: usize = 32_768;
/// Bytes of the request body of one conversation round.
pub const AI_CONVERSATION_BYTES: usize = 524_288;

/// One turn of a conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Turn {
    User { text: String },
    Assistant { text: String, calls: Vec<Call> },
    ToolResults(Vec<ToolOutput>),
}

/// A tool call of a provider reply.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: serde_json::Value,
}

/// The result of one tool call, as sent back to the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

impl AiService {
    /// The preview of the next round of conversation `conversation_id` of the
    /// window labelled `origin`, after its tool results; no network IO.
    pub async fn ai_continue(
        &self,
        engine: &Engine,
        origin: Option<&str>,
        conversation_id: &str,
    ) -> Result<AiPreview, EngineError> {
        todo!()
    }

    /// Drops conversation `conversation_id` of the window labelled `origin`;
    /// `true` when it existed.
    pub fn conversation_end(
        &self,
        engine: &Engine,
        origin: Option<&str>,
        conversation_id: &str,
    ) -> bool {
        todo!()
    }

    /// Drops every conversation of the window labelled `label`, on every engine.
    pub fn forget_origin(&self, label: &str) {
        todo!()
    }
}

#[cfg(test)]
mod tests;
