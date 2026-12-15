//! Source control acceptance of the app through IPC on `MockRuntime` with the real
//! engine: the 15 commands (registration, thin bodies, bindings), the main and Git
//! window capabilities, the IPC error of a refused commit, the Git window
//! (`git-<ULID>`, `?view=git`, reused, closed with the last main window), the Window
//! menu entry, and `git://changed` to the engine's windows only.
//! Fixture: `support.rs` (workspaces created through IPC, made Git repositories with the
//! git command line under an isolated config).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m10::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-19.a, b, d | `ipc::ac19_*` |
//! | AC-20.a–d | `events::ac20_*` |

mod events;
mod ipc;
mod support;
