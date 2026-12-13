//! Runner acceptance of the app, through IPC on `MockRuntime` as the webview does it: the
//! runner window and its capability, runs started from it with their events on
//! `run://<run_id>`, cancel, Open Request, the report export and the trust / prompt gate.
//! Fixture (`support.rs`): a recording local server and `shop-api` in a temp folder,
//! opened through IPC and trusted; a copy elsewhere is not.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m5c::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-16.a–f, h, i | `windows::ac16_*` (AC-16.g native effects: checked by hand) |
//! | AC-17.d | `menu::ac17_d_request_menu_has_run_folder_as_run_collection` |
//! | AC-21.a–c | `run::ac21_*` |
//! | AC-22.a, d | `run::ac22_*` |
//! | AC-24.b, c | `run::ac24_*` |
//! | AC-25.b, c | `run::ac25_*` |
//! | AC-26.a–c | `run::ac26_*` |

mod menu;
mod run;
pub(crate) mod support;
mod windows;
