//! gRPC and MCP acceptance of the CLI, black-box through the `sendrook` binary:
//! `sendrook send` calls gRPC methods and MCP tools, `sendrook run` skips them.
//! Fixture: `support.rs` (the `rpc-api` workspace, gRPC and MCP fixture servers).
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m7b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-17.a–j | `cli::ac17_*` (AC-17.j engine side: `sendrook-engine` `m7b::interop`) |

mod cli;
mod support;
