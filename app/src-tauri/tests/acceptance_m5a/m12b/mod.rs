//! Acceptance of the app side of the local MCP server, black-box through the public API
//! of `sendrook_mcp_server` (`McpServer`, `Toolbox`, `Activity`, `session_id`) and
//! `sendrook_mcp::server` (`Dispatcher`) on machine E, server S, workspaces W, U, N, the
//! fake asker K and the fake workspaces F of `support.rs`; server A is reached over raw
//! HTTP/1.1 on loopback.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-03.a–i | `protocol::ac03_*` |
//! | AC-04.a–j | `protocol::ac04_*` |
//! | AC-05.a–e | `protocol::ac05_*` |
//! | AC-06.a–c | `protocol::ac06_*` |
//! | AC-07.a–g | `server::ac07_*` |
//! | AC-08.a–e | `security::ac08_*` |
//! | AC-09.a–d | `security::ac09_*` |
//! | AC-10.a–e | `server::ac10_*` |
//! | AC-11.a–e | `tools::ac11_*` |
//! | AC-12.a–c | `tools::ac12_*` |
//! | AC-13.a–e | `tools::ac13_*` |
//! | AC-14.b–d | `tools::ac14_*` |
//! | AC-15.b–c | `tools::ac15_*` |
//! | AC-16.a–i | `tools::ac16_*` |
//! | AC-17.b–e | `tools::ac17_*` |
//! | AC-18.a–d | `tools::ac18_*` |
//! | AC-19.a–e | `server::ac19_*` |
//! | AC-20.a–c | `server::ac20_*` |
//! | AC-23.a–f | `ipc::ac23_*` |
//! | AC-24.a–l | `ipc::ac24_*` |
//! | AC-25.a–d | `ipc::ac25_*` |
//!
//! Elsewhere: AC-08.f and AC-20.d (paused tokio clock: lib `listen::`, `service::`),
//! AC-14.a, AC-15.a, AC-17.a (engine suite), AC-21–AC-22 (cli suite).

mod ipc;
mod protocol;
mod security;
mod server;
mod support;
mod tools;
