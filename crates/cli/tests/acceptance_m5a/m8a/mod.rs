//! GraphQL subscription and Socket.IO acceptance of the CLI, black-box through the
//! `sendrook` binary: `sendrook send` refuses both with a setup error.
//! Fixture: `support.rs` (the `dialects-api` workspace, `sendrook_engine::fixture`).
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m8a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-16.a–b | `cli::ac16_*` (AC-16.c–f: `sendrook-engine` `m8a::skip`) |

mod cli;
mod support;
