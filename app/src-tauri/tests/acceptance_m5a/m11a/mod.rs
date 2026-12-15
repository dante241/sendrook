//! Themes and templates acceptance of the app through IPC on `MockRuntime` with the real
//! engine: the 14 commands (registration, thin bodies, bindings), the main, Settings and
//! Extensions capabilities, a coded IPC error, `AppInfo.color_theme`, `themes://changed`
//! and `templates://changed`, the native theme after an install, and the Extensions
//! window (one window, binding, `extensions://select`, Window menu entry).
//! Fixture: `support.rs` (workspaces W and W2 created through IPC).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m11a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-09.c | `ipc::ac09_c_native_theme_calls_pass_the_effective_mode` |
//! | AC-18.a–h | `ipc::ac18_*` |
//! | AC-19.a–e | `window::ac19_*` |

mod ipc;
mod support;
mod window;
