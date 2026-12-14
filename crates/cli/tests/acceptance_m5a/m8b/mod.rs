//! MQTT and SOAP acceptance of the CLI, black-box through the `sendrook` binary.
//! Fixture: `support.rs` (the `mqtt-soap-api` workspace, `sendrook_engine::fixture`).
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m8b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-16.a, f | `cli::ac16_*` (AC-16.b–e, g: `sendrook-engine` `m8b::skip`) |
//! | AC-21.h (stderr) | `cli::ac21_h_*` (run report, history: `sendrook-engine` `m8b::soap_send`) |

mod cli;
mod support;
