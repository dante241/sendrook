//! The `send_request` tool: asks the user, then sends and returns the masked exchange.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use sendrook_mcp::server::{CallCx, CallError, ToolResult};
use serde_json::Value;

use super::Toolbox;

/// `send_request {workspace, request_id, environment?}`.
pub(super) async fn send_request(
    toolbox: &Toolbox,
    args: Value,
    cx: CallCx,
) -> Result<ToolResult, CallError> {
    todo!()
}

#[cfg(test)]
mod tests;
