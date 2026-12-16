//! M12A acceptance of the app: the assistant commands through IPC on `MockRuntime`
//! with the real engine and the engine's fake provider (`sendrook_engine::fixture::ai`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-21.a–f | `ipc::ac21_*` |

mod ipc;
