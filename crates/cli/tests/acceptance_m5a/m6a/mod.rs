//! Load test, HTML report and GitHub Action acceptance of the CLI, black-box through the
//! `sendrook` binary and the files at the repo root: `sendrook load` (output, flags, exit
//! codes, reports), `sendrook run --reporter html`, `action.yml`, `action/summary.sh`,
//! `action/selftest/` and the `action` job of `ci.yml`. Fixture (`support.rs`): the local
//! server of the "Fixture chung" and the `load-api` workspace made by `sendrook init`;
//! `reports.rs` (the engine suite's literals) gives `shop` to `summary.sh`.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m6a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-15.d | `load::ac15_d_cli_thresholds` |
//! | AC-16.a–f | `load::ac16_*` |
//! | AC-17.a–e | `load::ac17_*` |
//! | AC-18.a–e | `load::ac18_*` |
//! | AC-19.c, d | `html::ac19_*` |
//! | AC-23.d | `html::ac23_d_cli_lang_vi_html_report` |
//! | AC-26.a–g | `action::ac26_*` |
//! | AC-27.a–c | `action::summary::ac27_*` (unix) |
//! | AC-27.d, e | `action::ac27_d_*`, `action::ac27_e_*` (AC-27.f by hand) |
//! | AC-28.d | `m5b::ac21_d_no_hardcoded::*` (same binary), `ac28_d_load_source_is_scanned` |

mod action;
mod html;
mod load;
#[path = "../../../../engine/tests/acceptance_m5a/m6a/reports.rs"]
mod reports;
mod support;

use std::path::Path;

/// The `no_hardcoded` scan reads every file of `src/`; `load.rs` is one of them.
#[test]
fn ac28_d_load_source_is_scanned() {
    assert!(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/load.rs")
            .is_file()
    );
}
