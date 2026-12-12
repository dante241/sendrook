//! Assertion acceptance of the CLI, black-box through the `sendrook` binary: rows of a
//! request in `sendrook run` / `sendrook send` output, JUnit and JSON, an untrusted copy,
//! report write errors and `sendrook run <target_path>` from the workspace root. Fixture
//! (`support.rs`): `shop-api` made with `sendrook init` plus collection `Shop`, and the
//! local server, in temp folders.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m5c::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-11.a–e | `assertions::ac11_*` |
//! | AC-15.d (CLI side) | `assertions::ac15_d_cli_report_write_error_stays_cli_io_exit_2` |
//! | AC-15.e (CLI side) | `assertions::ac15_e_run_target_paths_from_the_workspace_root` |

mod assertions;
mod support;
