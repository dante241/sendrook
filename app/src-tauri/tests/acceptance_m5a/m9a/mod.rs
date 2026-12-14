//! Spec design acceptance of the app through IPC on `MockRuntime`, as the webview does it:
//! the `spec_*` commands against the engine's real spec storage, watcher and sync (error
//! codes, `spec://changed` to the API Design window only, `workspace://changed` to `main`
//! after a sync from the API Design window) and `window_open_api_design` (label, URL,
//! reuse, no workspace, close with the last main window). Listeners are confirmed live
//! by a probe before the event is triggered.
//! Fixture: `support.rs` (a new workspace `Pets` with `specs/pets.yaml` = `PETS_V1`,
//! open in `main`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m9a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-22.b, .f, .g | `ipc::ac22_*` |
//! | AC-23.a–d | `window::ac23_*` |

mod ipc;
mod support;
mod window;
