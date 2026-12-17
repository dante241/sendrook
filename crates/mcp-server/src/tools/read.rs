//! The read tools: `list_workspaces`, `list_collections` and `get_request`.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use serde_json::Value;

use super::Toolbox;
use sendrook_mcp::server::{CallError, ToolResult};

/// `list_workspaces {}`.
pub(super) async fn list_workspaces(toolbox: &Toolbox) -> Result<ToolResult, CallError> {
    todo!()
}

/// `list_collections {workspace, query?, cursor?}`.
pub(super) async fn list_collections(
    toolbox: &Toolbox,
    args: Value,
) -> Result<ToolResult, CallError> {
    todo!()
}

/// `get_request {workspace, request_id, environment?}`.
pub(super) async fn get_request(toolbox: &Toolbox, args: Value) -> Result<ToolResult, CallError> {
    todo!()
}

#[cfg(test)]
mod tests;
