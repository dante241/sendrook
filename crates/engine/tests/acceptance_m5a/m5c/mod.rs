//! Assertion and runner acceptance suite of the engine, black-box through the public API:
//! assertion rows on disk, their evaluation in the one send pipeline (tab, `execute`,
//! history, `run_collection`, `send_json`), JSON Schema / OpenAPI rows, the iterations a
//! run keeps, `Engine::run_plan`, `Engine::run_preflight`, `report::write_run_report` and
//! the new codes. Fixture (`support.rs`): the local server of the "Fixture chung" (every
//! request recorded): `/status/<n>`, `/json`, `/orders/<id>` (+ `/bad`, `/hal`,
//! `missing`), `/orders/summary`, `/v1/orders/<id>`, `/login`, `/slow`, `/big`, `/text`,
//! `/schema.json`; and the `shop-api` workspace with its specs and schemas, in temp folders.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m5c::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–e | `model::ac01_*` |
//! | AC-02.a–f | `eval::ac02_*` |
//! | AC-03.a–h | `eval::ac03_*` |
//! | AC-04.a–f | `pipeline::ac04_*` |
//! | AC-05.a–e | `pipeline::ac05_*` |
//! | AC-06.a–e | `schema::ac06_*` |
//! | AC-07.a–i | `schema::ac07_*` |
//! | AC-08.a | `model::ac08_a_reason_absent_when_none_and_old_json_reads` |
//! | AC-08.b | `codes::ac08_b_assert_codes_registered_with_en_and_vi_messages` |
//! | AC-08.c, d | `eval::ac08_*` |
//! | AC-14.a–d | `runner::ac14_*` |
//! | AC-15.a–f | `runner::ac15_*` (CLI side of d, e: `sendrook-cli` `m5c::`) |
//! | AC-25.c | `runner::ac25_c_written_reports_hold_no_secret` (app side: `sendrook-app` `m5c::`) |
//! | AC-28.a | `codes::ac28_a_new_codes_registered_with_en_and_vi_messages` |

mod codes;
mod eval;
mod model;
mod pipeline;
mod runner;
mod schema;
mod support;
