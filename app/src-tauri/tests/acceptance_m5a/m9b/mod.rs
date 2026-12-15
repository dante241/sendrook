//! Mock server acceptance of the app through IPC on `MockRuntime`, as the webview does it:
//! the 8 `mock_*` commands against the engine's real mock servers (registration, thin
//! bodies, bindings, capabilities, error objects, a saved mock and a taken port), the
//! `mock://traffic` / `mock://changed` events to the API Design window only, and the
//! mocks of an engine stopped when its last API Design window closes. Listeners are
//! confirmed live by a probe before the event is triggered; traffic records are waited
//! for with `eventually`.
//! Fixture: `support.rs` (a new workspace `Users` with `specs/users.yaml` = `MOCK_USERS`,
//! open in `main`, and its API Design window; saved mocks on port 0 or a held port).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m9b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-24.a–e | `ipc::ac24_*` |
//! | AC-25.a–d | `events::ac25_*` |

mod events;
mod ipc;
mod support;
