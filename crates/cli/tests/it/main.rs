//! The CLI integration tests that need no `acceptance` feature and no fixed port, linked
//! into one binary instead of one per file. The files stay where they are and load as
//! modules, so a file runs by filter: `cargo test -p sendrook-cli --test it cli::`.
//!
//! Why a binary of its own: `acceptance` only builds with the `acceptance` feature, and
//! `run_cli` compiles the mock suite that locks port 4010; these files need neither.

#[path = "../acceptance_extra.rs"]
mod acceptance_extra;
#[path = "../auth_net_cli.rs"]
mod auth_net_cli;
#[path = "../cli.rs"]
mod cli;
#[path = "../interop_cli.rs"]
mod interop_cli;
#[path = "../interop_cli_m4c.rs"]
mod interop_cli_m4c;
#[path = "../interop_cli_r2.rs"]
mod interop_cli_r2;
#[path = "../interop_cli_ship.rs"]
mod interop_cli_ship;
#[path = "../lang.rs"]
mod lang;
#[path = "../no_hardcoded.rs"]
mod no_hardcoded;
#[path = "../send_scripts.rs"]
mod send_scripts;
#[path = "../vars_cli.rs"]
mod vars_cli;
