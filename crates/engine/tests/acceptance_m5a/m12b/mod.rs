//! Acceptance of the engine side of the local MCP server, black-box through the public
//! API (`sendrook_model` server types, `EngineError` codes and `errors.ftl`,
//! `Engine::{request_masked, trusted_gate, send_json_masked}`) on machine E, server S and
//! workspaces W and U of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–e | `model::ac01_*` |
//! | AC-02.a–c | `codes::ac02_*` |
//! | AC-14.a | `masked::ac14_a_*` |
//! | AC-15.a | `masked::ac15_a_*` |
//! | AC-17.a, AC-17.e | `masked::ac17_*` |
//!
//! Elsewhere: AC-01.c `secret_key` and AC-01.f (runner `mcp_settings`), AC-03–AC-20
//! (app suite), AC-21–AC-22 (cli suite), AC-23–AC-25 (app commands), AC-26–AC-30 (UI),
//! AC-31–AC-34 (gate steps and layering), AC-31.e and AC-35 (manual).

mod codes;
mod masked;
mod model;
mod support;
