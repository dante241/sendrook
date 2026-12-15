//! Mock server acceptance of the engine, black-box through the public API
//! (`Engine::mock_*`, `sendrook_spec::mock`, raw HTTP to the running mock) on the temp
//! workspaces and scenario E of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m9b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-03.a–f, AC-04.a–d, AC-05.a–e | `route::ac03_*`, `route::ac04_*`, `route::ac05_*` |
//! | AC-06.a–i, AC-07.a–f, h, AC-08.a–d, AC-09.a–c | `respond::ac06_*` … `respond::ac09_*` (AC-07.g, i: `sendrook-spec` `mock::prefer::`, `sendrook-import` `resolver_`) |
//! | AC-10.a–e, AC-11.a–e, AC-12.a | `serve::ac10_*`, `serve::ac11_*`, `serve::ac12_*` |
//! | AC-13.a–d, AC-14.a–d, AC-15.a–e | `live::ac13_*`, `live::ac14_*`, `live::ac15_*` |
//! | AC-16.a–f, AC-17.a–b | `reload::ac16_*`, `reload::ac17_*` |
//! | AC-18.a–g | `saved::ac18_*` |
//! | AC-19.a–g | `examples::ac19_*` |
//! | AC-20.a–b | `demo::ac20_*` |

mod demo;
mod examples;
mod live;
mod reload;
mod respond;
mod route;
mod saved;
mod serve;
mod support;
