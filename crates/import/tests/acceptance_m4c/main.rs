#![cfg(feature = "acceptance")]
//! Interop acceptance suite for `sendrook-import`, black-box over the pure public
//! functions: `detect`, `parse`, `parse_file`, `bruno::{parse, parse_collection}`,
//! `har::parse`, `swagger2::parse` and `openapi::parse`. Fixtures are the shared hand-built
//! `drop/` tree (`drop.rs`) plus small inline documents; the golden files of real exports
//! are checked by the per-importer tests, not here.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance m4c::`.

mod bruno;
mod bruno_collection;
mod detect;
mod drop;
mod har;
mod support;
mod swagger2;
