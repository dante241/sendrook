//! `sendrook mock`, black-box through the binary. The tests are the CLI mock suite of
//! the acceptance binary, compiled into this binary from their file (not copied), so
//! `--test run_cli mock::` runs them without the `acceptance` feature.
//!
//! Clause map: AC-21.a–d → `acceptance::ac21_*` (AC-21.e: `--test it no_hardcoded::`) ·
//! AC-22.a–g → `acceptance::ac22_*` · AC-23.a–c → `acceptance::ac23_*`.

#[path = "../acceptance_m5a/m9b/mock.rs"]
mod acceptance;
