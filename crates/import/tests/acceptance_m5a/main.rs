#![cfg(feature = "acceptance")]
//! Acceptance suite of `sendrook-import` for scripts: Postman `event` lists imported as
//! typed `scripts` and exported back, Bruno scripts still kept verbatim, and HAR /
//! OpenAPI exports dropping scripts with a warning. Fixture: the shared
//! `old.postman_collection.json` (`support.rs`).
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-03.a | `postman::ac03_a_collection_prerequest_becomes_pre_request` |
//! | AC-03.b | `postman::ac03_b_test_exec_lines_joined` |
//! | AC-03.c | `postman::ac03_c_only_the_odd_event_is_kept_with_a_warning` |
//! | AC-03.e | `postman::ac03_e_export_writes_events_back` |
//! | AC-03.f | `postman::ac03_f_request_without_scripts_has_no_event` |
//! | AC-03.g | `postman::ac03_g_bruno_scripts_still_kept_in_extra` |
//! | AC-03.h | `postman::ac03_h_har_and_openapi_drop_scripts_with_one_warning` |

#[path = "../common/mod.rs"]
mod common;
#[path = "../acceptance_m4/helpers.rs"]
mod helpers;
#[path = "../acceptance_m4/main.rs"]
mod m4;
#[path = "../acceptance_m4c/main.rs"]
mod m4c;

mod m5c;
mod m7a;
mod m7b;
mod m8a;
mod m8b;
mod m9a;
mod postman;
mod support;
