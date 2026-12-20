//! Integration tests of `sendrook-storage`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-storage --test it <file>::`.

#[path = "../history_store.rs"]
mod history_store;
