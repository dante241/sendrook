//! GraphQL subscription and Socket.IO acceptance of the app through IPC on `MockRuntime`,
//! as the webview does it: the Socket.IO kind and the graphql-ws block on the engine
//! draft, subscription and Socket.IO sessions with their `session://<tab>` events,
//! `session_emit`, the capability and the window that owns a tab. Fixture: `support.rs`
//! (`dialects-api` over the engine's Socket.IO and graphql-ws fixtures, open in `main`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m8a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-03.a–e | `kinds::ac03_*` |
//! | AC-19.a–e | `ipc::ac19_*` |

mod ipc;
mod kinds;
mod support;
