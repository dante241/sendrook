#![cfg(feature = "acceptance")]
//! Interop acceptance suite for the engine: batch import preview over paths
//! (`import_preview_paths`, `import_preview_text`) and commit by item key
//! (`import_commit(id, parent, include, rev)`), HAR 1.2 and OpenAPI 3.0.3 export of
//! collections and folders (`export_items`, `export_items_to`) with masking, and the new
//! error/warning codes. Fixtures: the shared `drop/` tree and the `cv-api` workspace
//! (`common.rs`), built in temp directories.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance m4c::`.
#![allow(clippy::disallowed_methods)]

mod batch;
mod batch_walk;
mod codes;
mod commit;
mod common;
mod export_har;
mod export_openapi;
mod export_rules;
