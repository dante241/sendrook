//! Automation acceptance of the engine, black-box through the public API: the monitor and
//! run history model, `schedule`, `load::spec_config`, the run table of
//! `sendrook_storage::History`, saved load tests and monitors, `Engine::run_monitor` /
//! `record_load_run` / `run_history_*` / `target_label`, and the new codes. Fixture
//! (`support.rs`): the load suite's recording server and the `ops-api` workspace of the
//! "Fixture chung" in temp folders.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m6b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–c | `model::ac01_*` (AC-01.d: `sendrook-app` `m6b::`) |
//! | AC-02.a–d | `load_spec::ac02_*` (AC-02.e, f: `sendrook-app` `m6b::`) |
//! | AC-03.a–e | `schedule::ac03_*` |
//! | AC-04.a–g | `store::ac04_*` |
//! | AC-05.a, c, d, e, g | `saved::ac05_*` (AC-05.b, f: `sendrook-app` `m6b::`) |
//! | AC-06.a–h | `monitor_run::ac06_*` |
//! | AC-20.a, b | `codes::ac20_*` |

mod codes;
mod load_spec;
mod model;
mod monitor_run;
mod saved;
mod schedule;
mod store;
mod support;
