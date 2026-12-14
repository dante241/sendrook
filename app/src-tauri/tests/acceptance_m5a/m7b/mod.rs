//! gRPC and MCP acceptance of the app through IPC on `MockRuntime`, as the webview does
//! it: request kinds on the engine draft, gRPC and MCP sessions and their
//! `session://<tab>` events, services, skeletons, MCP lists and calls, the capability,
//! the trust question of local commands and the login-shell `PATH`. Fixture: `support.rs`
//! (`rpc-api` over the gRPC and MCP crate fixtures, open in `main`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m7b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-03.a–e | `kinds::ac03_*` |
//! | AC-12.l | `ipc::ac12_l_*` |
//! | AC-19.a–i | `ipc::ac19_*` |

mod ipc;
mod kinds;
mod support;
