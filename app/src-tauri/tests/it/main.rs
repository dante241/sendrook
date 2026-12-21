//! The app integration tests that need no `acceptance` feature, linked into one binary
//! instead of one per file. The files stay where they are and load as modules, so a file
//! runs by filter: `cargo test -p sendrook-app --test it bindings::`.
//!
//! Why a binary of its own: `acceptance` only builds with the `acceptance` feature, and
//! `run_ipc` keeps its own tree; these files need neither.

/// The app's real context (capabilities included). `generate_context!` emits a
/// `#[no_mangle]` symbol, so it expands once per test binary, here; every module calls
/// `crate::context()`.
pub fn context() -> tauri::Context<tauri::test::MockRuntime> {
    tauri::generate_context!()
}

#[path = "../acceptance_m4c/support.rs"]
mod support;

#[path = "../bindings.rs"]
mod bindings;
#[path = "../chrome.rs"]
mod chrome;
#[path = "../contract.rs"]
mod contract;
#[path = "../cookies_ipc.rs"]
mod cookies_ipc;
#[path = "../detach_draft.rs"]
mod detach_draft;
#[path = "../distribution.rs"]
mod distribution;
#[path = "../history_ipc.rs"]
mod history_ipc;
#[path = "../import_ipc.rs"]
mod import_ipc;
#[path = "../ipc.rs"]
mod ipc;
#[path = "../menu.rs"]
mod menu;
#[path = "../trust_ipc.rs"]
mod trust_ipc;
#[path = "../windows.rs"]
mod windows;
#[path = "../workspaces.rs"]
mod workspaces;
