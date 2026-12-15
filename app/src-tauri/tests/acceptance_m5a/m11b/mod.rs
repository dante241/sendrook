//! M11B acceptance of the app: the plugin commands through IPC on `MockRuntime` with the
//! real engine (registration, capabilities, a coded error, `plugins://changed`,
//! `themes://changed`/`settings://changed` for plugin themes, thin bodies). Plugin
//! modules are `sendrook_engine::fixture::plugin_wasm` written to a temp folder.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m11b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-30.a–f | `ipc::ac30_*` |

mod ipc;
