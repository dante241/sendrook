//! MQTT and SOAP acceptance of the app through IPC on `MockRuntime`, as the webview does
//! it: MQTT sessions with `session_publish` / `session_subscribe` / `session_unsubscribe`
//! and their `session://<tab>` events, the commands other session kinds refuse,
//! `soap_operations` / `soap_envelope`, the capability and the window that owns a tab.
//! Fixture: `support.rs` (`mqtt-soap-api` over the engine's MQTT broker and SOAP server,
//! open in `main`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m8b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-15.a–d, g, h | `ipc::ac15_*` |
//! | AC-15.e–f | `soap_ipc::ac15_*` |

mod ipc;
mod soap_ipc;
mod support;
