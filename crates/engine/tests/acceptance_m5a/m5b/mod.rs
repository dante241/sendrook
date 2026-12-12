//! Runner acceptance suite of the engine, black-box through the public API: the runner
//! types, `Engine::run_collection` (targets, iterations, data rows, errors, delay, stop on
//! failure, cancel, events, no history, masking, trust), `load_run_data`, the reports and
//! `Engine::send_json`, and the new codes. Fixture (`support.rs`): the local server that
//! records each request with its arrival time and the `shop-api` workspace in temp folders.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m5b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–f | `model::ac01_*` |
//! | AC-02.a–h | `targets::ac02_*` |
//! | AC-03.a–h | `iterations::ac03_*` |
//! | AC-04.a–h, AC-05.a–f | `data::ac04_*`, `data::ac05_*` |
//! | AC-06.a–f | `scope::ac06_*` |
//! | AC-07.a–d | `iterations::ac07_*` |
//! | AC-08.a–h | `errors::ac08_*` |
//! | AC-09.a–c, AC-10.a–c, AC-11.a–c | `flow::ac09_*`, `flow::ac10_*`, `flow::ac11_*` |
//! | AC-12.a–e | `events::ac12_*` |
//! | AC-13.a–c, AC-14.a–e | `safety::ac13_*`, `safety::ac14_*` |
//! | AC-15.a–d | `trust::ac15_*` |
//! | AC-18.a–g, AC-19.a, AC-19.g | `report::ac18_*`, `report::ac19_*` |
//! | AC-20.g, AC-20.i | `send_json::ac20_*` |
//! | AC-21.a, AC-21.b | `codes::ac21_*` |

mod codes;
mod data;
mod errors;
mod events;
mod flow;
mod iterations;
mod model;
mod report;
mod safety;
mod scope;
mod send_json;
mod support;
mod targets;
mod trust;
