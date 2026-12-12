//! Runner acceptance suite of the CLI, black-box through the `sendrook` binary: `run`
//! (targets, flags, output, exit codes, reports), `send --format json`, `--trust` and the
//! help texts. Fixture (`support.rs`, `server.rs`, `workspace.rs`): the local server that
//! records each request with its arrival time and the `shop-api` workspace made with
//! `sendrook init`.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m5b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-07.e | `trust::ac07_e_run_writes_no_workspace_file` |
//! | AC-15.e–g | `trust::ac15_*` |
//! | AC-16.a–i | `run::ac16_*` |
//! | AC-17.a–g | `exit::ac17_*` |
//! | AC-18.h | `reports::ac18_h_junit_export_counts` |
//! | AC-19.b–f, AC-19.h | `reports::ac19_*` |
//! | AC-20.a–f, AC-20.h, AC-20.j, AC-20.k | `send::ac20_*` |
//! | AC-21.c | `help::ac21_c_run_and_send_help_describe_the_new_flags` |
//! | AC-21.d | `ac21_d_no_hardcoded::*` (the `no_hardcoded` guard) |

#[path = "../../no_hardcoded.rs"]
mod ac21_d_no_hardcoded;
mod exit;
mod help;
mod reports;
mod run;
mod send;
mod server;
mod support;
mod trust;
mod workspace;
