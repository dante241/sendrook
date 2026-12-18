//! The local MCP server of Sendrook: the tools AI apps call on trusted workspaces, the
//! localhost Streamable HTTP listener with its access token, the activity log, and the
//! stdio bridge of the CLI. Every listener binds `127.0.0.1` only.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

use std::time::Duration;

mod bridge;
mod listen;
mod service;
mod token;
mod tools;

pub use bridge::{NoAsker, OneWorkspace, bridge_blocking, probe_blocking, serve_stdio_blocking};
pub use sendrook_mcp::server::{BoxFuture, CallCx, Tools};
pub use service::{Activity, McpServer, McpServerEvent};
pub use token::{read_token, session_id};
pub use tools::{Decision, PermissionAsk, PermissionAsker, Toolbox, Workspaces};

/// How long a send waits for the user's answer.
pub const PERMISSION_TIMEOUT: Duration = Duration::from_secs(45);
/// Most activity entries kept in memory.
pub const ACTIVITY_MAX: usize = 100;
/// Most response body bytes a send returns.
pub const BODY_CAP: usize = 32 * 1024;
/// Request nodes on one page of `list_collections`.
pub const PAGE_SIZE: usize = 200;
/// Most permission questions waiting at once.
pub const MAX_PENDING_ASKS: usize = 8;
/// How long a client counts as connected after its last call, in milliseconds.
pub const CLIENT_SEEN_MS: u64 = 600_000;
/// How long the listener waits for the request headers.
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Lowest port the server may listen on.
pub const PORT_MIN: u16 = sendrook_model::MCP_SERVER_PORT_MIN;
