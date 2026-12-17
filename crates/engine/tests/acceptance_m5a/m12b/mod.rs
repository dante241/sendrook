//! Acceptance of the engine side of the local MCP server, black-box through the public
//! API (`sendrook_model` server types, `EngineError` codes and `errors.ftl`,
//! `Engine::{request_masked, trusted_gate, send_json_masked}`) on machine E, server S and
//! workspaces W and U of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12b::`.
//!
//! Elsewhere: the token's `secret_key` and secret refusal (runner `mcp_settings`), the
//! server and its tools (app suite), the stdio bridge (cli suite), the app commands, the
//! UI, the gate steps and layering, and the manual checks.

mod codes;
mod masked;
mod model;
mod support;
