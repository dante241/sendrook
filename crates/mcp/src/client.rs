//! The MCP client: handshake, list and call.

use std::convert::Infallible;

use sendrook_model::{McpCallKind, McpCallResult, McpEntry};
use tokio_util::sync::CancellationToken;

use crate::error::McpError;

/// A connected MCP session; shared as `Arc<Client>`, so every call takes `&self`.
#[derive(Debug)]
pub struct Client {
    /// No session can be opened yet.
    never: Infallible,
}

impl Client {
    /// The tools, resources or prompts of the server.
    pub async fn list(&self, _kind: McpCallKind) -> Result<Vec<McpEntry>, McpError> {
        match self.never {}
    }

    /// Calls tool, reads resource or gets prompt `name`.
    pub async fn call(
        &self,
        _kind: McpCallKind,
        _name: &str,
        _arguments: Option<serde_json::Value>,
        _cancel: CancellationToken,
    ) -> Result<McpCallResult, McpError> {
        match self.never {}
    }

    /// Ends the session and its transport.
    pub async fn close(&self) {
        match self.never {}
    }
}

#[cfg(test)]
#[path = "client/tests.rs"]
mod tests;
