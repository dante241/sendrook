#![cfg(feature = "acceptance")]
//! Acceptance suite of the request history: black-box through the engine and store
//! public API, a localhost HTTP server, an in-memory secret store and temp data dirs.
//!
//! Clause → module (test names carry the clause id):
//! - AC-01.a–c `layering` · AC-01.d–f `store`
//! - AC-02.a–f, h `record` (AC-02.g: CLI suite)
//! - AC-03 `write_failed` · AC-04 `mask` · AC-05 `body` · AC-06 `retention`
//! - AC-07 `search` · AC-08 `manage` · AC-09 `open` · AC-10 `save` · AC-11 `compare`
//! - AC-12 `data_dir` · AC-14 `trash` · AC-20.a, c `codes`
#![allow(clippy::disallowed_methods)]

mod body;
mod codes;
mod common;
mod compare;
mod data_dir;
mod layering;
mod manage;
mod mask;
mod open;
mod record;
mod retention;
mod save;
mod search;
mod store;
mod trash;
mod write_failed;
