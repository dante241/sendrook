#![cfg(feature = "acceptance")]
//! Acceptance suite of phase M4 (import-export) for `sendrook-import`: black-box over the
//! pure public functions `detect`, `parse`, `postman::{parse, parse_environment}`,
//! `insomnia::parse`, `openapi::parse`, `curl::{parse, parse_request}`,
//! `export::curl::render`, `export::snippet::render` and `export::postman::export`.
//! Fixtures are hand-built in `fixtures/` in the real export formats (D8); the shared
//! helpers of T1 (`tests/common/`: `renumber`, `assert_golden`, `cases`) are reused.
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m4`.
//!
//! Clause → test map: `crates/engine/tests/acceptance_m4/CLAUSES.md`.
#![allow(clippy::disallowed_methods)]

#[path = "../common/mod.rs"]
mod common;

mod curl;
mod curl_export;
mod detect;
mod helpers;
mod insomnia;
mod openapi;
mod postman;
mod postman_export;
mod purity;
mod snippet;
