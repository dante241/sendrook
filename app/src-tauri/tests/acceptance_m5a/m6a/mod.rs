//! HTML report export acceptance of the app, through IPC on `MockRuntime` as the webview
//! does it: `run_report_name` / `run_export` of the `html` kind in a runner window, the
//! language of the written page, and the regenerated bindings. Fixture (`support.rs`): a
//! small `load-api` opened and trusted, with a finished run in its runner.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m6a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.d | `export::ac01_d_bindings_have_html_kind_and_no_load_types` |
//! | AC-23.e | `export::ac23_e_export_follows_the_settings_language` |
//! | AC-24.e | `export::ac24_e_report_name_and_export_html` |

mod export;
mod support;
