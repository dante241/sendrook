//! `sendrook mcp`, black-box through the binary. The tests are the CLI `mcp` suite of
//! the acceptance binary, compiled into this binary with its fixture from their files
//! (not copied), so `--test run_cli mcp::` runs them without the `acceptance` feature.
//!
//! Clause map: AC-22.a–f → `acceptance::ac22_*` (fixture: `support`).

#[path = "../acceptance_m5a/m12b/support.rs"]
mod support;

#[path = "../acceptance_m5a/m12b/cli.rs"]
mod acceptance;
