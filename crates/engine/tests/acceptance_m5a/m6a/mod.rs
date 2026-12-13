//! Load test and HTML report acceptance of the engine, black-box through the public API:
//! the load types, `load::*` parsing and metrics, `chart::axis`, `Engine::load_plan` /
//! `load_test` / `load_test_blocking` on the one send pipeline, `report::load_json`,
//! `run_html`, `load_html`, the report files and the new codes. Fixture (`support.rs`,
//! `reports.rs`): the local server of the "Fixture chung" (every request recorded), the
//! `load-api` workspace in temp folders and the report literals `shop`, `spike`, `empty`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m6a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–c | `model::ac01_*` (AC-01.d: `sendrook-app` `m6a::`) |
//! | AC-02.a–f | `plan::ac02_*` |
//! | AC-03.a–d | `metrics::ac03_*` |
//! | AC-04.a–c | `scope::ac04_*` |
//! | AC-05.a–e | `scope::ac05_*` |
//! | AC-06.a–e | `scope::ac06_*` |
//! | AC-07.a–e | `plan::ac07_*` |
//! | AC-08.a–e | `drive::ac08_*` |
//! | AC-09.a–e | `drive::ac09_*` |
//! | AC-10.a–d | `drive::ac10_*` |
//! | AC-11.a–d | `plan::ac11_*` |
//! | AC-12.a–g | `metrics::ac12_*` |
//! | AC-13.a–c | `metrics::ac13_*` |
//! | AC-13.d | `drive::ac13_d_report_axis_from_largest_p99` |
//! | AC-14.a–f | `report::ac14_*` |
//! | AC-15.a, b | `metrics::ac15_*` (CLI side d: `sendrook-cli` `m6a::`) |
//! | AC-15.c | `drive::ac15_c_report_thresholds_are_evaluated` |
//! | AC-19.a, b | `report::ac19_*` (CLI side c, d: `sendrook-cli` `m6a::`) |
//! | AC-20.a–g | `html::ac20_*` |
//! | AC-21.a–d | `html::ac21_*` |
//! | AC-22.a–f | `html_load::ac22_*` |
//! | AC-23.a–c | `html_load::ac23_*` (d: `sendrook-cli`, e: `sendrook-app` `m6a::`) |
//! | AC-28.a–c | `codes::ac28_*` (d: `sendrook-cli` `m6a::`) |

mod codes;
mod drive;
mod html;
mod html_load;
mod metrics;
mod model;
mod plan;
mod report;
mod reports;
mod scope;
pub(crate) mod support;
