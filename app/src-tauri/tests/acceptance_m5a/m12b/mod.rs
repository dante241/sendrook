//! Acceptance of the app side of the local MCP server, black-box through the public API
//! of `sendrook_mcp_server` (`McpServer`, `Toolbox`, `Activity`, `session_id`) and
//! `sendrook_mcp::server` (`Dispatcher`) on machine E, server S, workspaces W, U, N, the
//! fake asker K and the fake workspaces F of `support.rs`; server A is reached over raw
//! HTTP/1.1 on loopback.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12b::`.
//!
//! Elsewhere: the header read timeout and client expiry (paused tokio clock: lib
//! `listen::`, `service::`), the engine halves of the tools (engine suite) and the
//! `mcp` command (cli suite).

mod ipc;
mod protocol;
mod security;
mod server;
mod support;
mod tools;
