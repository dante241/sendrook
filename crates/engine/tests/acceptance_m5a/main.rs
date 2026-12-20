#![cfg(feature = "acceptance")]
//! Script acceptance suite for the engine: typed scripts on disk and old Postman
//! `scripts:` lists, the send pipeline with pre-request/post-response scripts, variable
//! writes, script errors and limits, `pm.sendRequest`, dependencies, workspace trust,
//! history, collection/folder scripts, the engine side of import, and the new codes.
//! Fixtures (`support.rs`): the local fixture server, the `team-api` workspace and
//! `old.postman_collection.json`, built in temp directories; `fixtures/history-v1.sqlite`
//! is a history database written before scripts existed.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–f | `store::ac01_*` |
//! | AC-02.a–g | `store::ac02_*` |
//! | AC-03.d | `import::ac03_d_import_source_counts_script_blocks` |
//! | AC-07.a–e | `pipeline::ac07_*` |
//! | AC-09.a–h | `pipeline::ac09_*` |
//! | AC-10.a–i | `vars::ac10_*` |
//! | AC-11.a–f | `errors::ac11_*` |
//! | AC-12.a–f | `send_request::ac12_*` |
//! | AC-13.a–d | `chain::ac13_*` |
//! | AC-14.a–g | `trust::ac14_*` |
//! | AC-14.h | `import::ac14_h_importing_scripts_drops_trust_plain_import_keeps_it` |
//! | AC-15.a–f | `trust::ac15_*` |
//! | AC-17.a, b, c, e | `history::ac17_*` |
//! | AC-18.a, b | `pipeline::ac18_*` |
//! | AC-20.e | `items::ac20_e_set_item_scripts_writes_the_collection_file` |
//! | AC-23.f | `trust::ac23_f_trusted_roots_through_symlink_untrusted_and_missing` |
//! | AC-24.a, b | `codes::ac24_*` |
//! | AC-27.a–c | `import::ac27_*` |
//! | AC-29.a–d | `vars::ac29_*` |
#![allow(clippy::disallowed_methods)]

// Earlier milestone suites, one module each (`cargo test … --features acceptance --test acceptance m4b::`).
#[path = "../acceptance_m1/main.rs"]
mod m1;
#[path = "../acceptance_m3/main.rs"]
mod m3;
#[path = "../acceptance_m3b/main.rs"]
mod m3b;
#[path = "../acceptance_m4/main.rs"]
mod m4;
#[path = "../acceptance_m4b/main.rs"]
mod m4b;
#[path = "../acceptance_m4c/main.rs"]
mod m4c;
#[path = "../acceptance_m4r/main.rs"]
mod m4r;

mod chain;
mod codes;
mod errors;
mod history;
mod import;
mod items;
mod m10;
mod m11a;
mod m11b;
mod m12a;
mod m12b;
mod m12c;
mod m12r;
mod m5b;
mod m5c;
mod m6a;
mod m6b;
mod m7a;
mod m7b;
mod m8a;
mod m8b;
mod m9a;
mod m9b;
mod pipeline;
mod send_request;
mod store;
mod support;
mod trust;
mod vars;
