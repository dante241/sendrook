//! Import / export acceptance of no-code assertions: Bruno `assert` blocks become rows,
//! exports to Postman v2.1, HAR and OpenAPI 3 drop rows with one warning per request.
//! Fixtures (`support.rs`): Bruno text with an `assert` block and a `Shop` collection whose
//! requests carry rows, built in memory.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m5c::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-09.a–e | `interop::ac09_*` |
//! | AC-10.a–c | `interop::ac10_*` |

mod interop;
mod support;
