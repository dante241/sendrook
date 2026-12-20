#![cfg(feature = "acceptance")]
//! M4 acceptance suite (engine): import preview/commit/undo, environment/globals import,
//! snippet export with environment and masking, Postman export to a file, D10 codes.
//! Written from the M4 spec only; clause → test map in `CLAUSES.md`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance m4::`.

mod codes;
mod common;
mod export;
mod export_collection;
mod import;
