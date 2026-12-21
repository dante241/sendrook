//! Run commands of the Runner window over IPC (`run_start`, `run_cancel`,
//! `run_report_name`, `run_export`) against a local server, workspace `shop-api` on
//! disk and a `runner-<ULID>` window opened through `window_open_runner`.
//!
//! Clause map: AC-21.a, AC-21.b → `progress`; AC-22.a, AC-22.d → `cancel`; AC-25.b,
//! AC-25.c, AC-15.d (`run_export`) → `export`; AC-21.c, AC-26.a, AC-26.c → `gate`.
//! Load commands → `load`; the LoadTest window (AC-07) → `loadtest_window`; monitor
//! and run history commands → `monitors`. Request kind over IPC (AC-03.h, AC-18.h) →
//! `session_ipc`; `graphql_schema` and live sessions (AC-06.h, AC-18.a–f) →
//! `session_live`. The in-app updater (launch check, `update_check`, `update_install`,
//! `update_pending`) → `update_ipc`.
#![allow(clippy::disallowed_methods)]

/// The app's real context (capabilities included). `generate_context!` emits a
/// `#[no_mangle]` symbol, so it expands once per test binary, here; every module calls
/// `crate::context()`.
pub fn context() -> tauri::Context<tauri::test::MockRuntime> {
    tauri::generate_context!()
}

mod m8b_ipc;
mod support;

mod ai_ipc;
mod cancel;
mod dialect_ipc;
mod export;
mod extensions_ipc;
mod gate;
mod git_ipc;
mod load;
mod loadtest_window;
mod mcp_server_ipc;
mod mock_ipc;
mod monitors;
mod plugins_ipc;
mod progress;
mod rpc_ipc;
mod rpc_live;
mod session_ipc;
mod session_live;
mod spec_ipc;
mod update_ipc;
