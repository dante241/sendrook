//! Acceptance of the agent mode of the assistant in the app, through IPC on
//! `MockRuntime`: the tools of the app (`AppState.mcp_tools`) called by the agent, the
//! permission ask routed to the asking window, the activity log, the IPC surface of
//! the conversation commands and the lifetime of a conversation with its window.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12c::`.

mod allow;
mod ipc;
mod lifetime;
mod support;
