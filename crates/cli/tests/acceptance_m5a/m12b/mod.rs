//! Acceptance of `sendrook mcp`: the stdio bridge to the app's server
//! (`sendrook_mcp_server::{bridge_blocking, probe_blocking}` against server A over
//! Toolbox X) and the single-workspace server of the binary when no app answers.
//! Fixture: `support.rs`.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m12b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-21.a–f | `bridge::ac21_*` |
//! | AC-22.a–f | `cli::ac22_*` |
//!
//! Elsewhere: AC-35.c (bridge mode of the binary with the OS keychain: manual).

mod bridge;
mod cli;
mod support;
