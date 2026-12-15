//! M11B acceptance of the engine: WASM plugins, black-box through the public API
//! (`sendrook_model` plugin types, `sendrook_engine::plugins` re-exports, `Engine`
//! plugin methods, sends, exports, templates, imports, themes, `sendrook_workspace`)
//! on machine M, servers S/S2 and workspace W of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m11b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–e | `model::ac01_*` |
//! | AC-02.a–c | `codes::ac02_*` |
//! | AC-04.a–d | `manifest::ac04_*` |
//! | AC-05.a–e | `manifest::ac05_*` |
//! | AC-06.a–e | `store::ac06_*` |
//! | AC-07.a–c | `store::ac07_*` |
//! | AC-08.a–d | `store::ac08_*` |
//! | AC-09.a–e | `store::ac09_*` |
//! | AC-10.a–d | `store::ac10_*` |
//! | AC-11.a–b | `store::ac11_*` |
//! | AC-12.a–d | `runtime::ac12_*` |
//! | AC-13.a–c | `runtime::ac13_*` |
//! | AC-14.a–b | `runtime::ac14_*` |
//! | AC-15.a | `runtime::ac15_a_cancelling_a_send_stops_the_guest` |
//! | AC-16.a–e | `manifest::ac16_*` |
//! | AC-17.a–g | `host::ac17_*` |
//! | AC-18.a–e | `host::ac18_*` |
//! | AC-19.a–b | `host::ac19_*` |
//! | AC-20.a–d | `host::ac20_*` |
//! | AC-21.a–d | `auth::ac21_*` |
//! | AC-22.a–e | `auth::ac22_*` |
//! | AC-23.a–e | `auth::ac23_*` |
//! | AC-25.a–c | `kinds::ac25_*` |
//! | AC-26.a–d | `kinds::ac26_*` |
//! | AC-27.a–d | `kinds::ac27_*` |
//! | AC-28.a–d | `kinds::ac28_*` |
//! | AC-29.a–e | `kinds::ac29_*` |
//! | AC-37.a–b | `demo::ac37_*` |
//!
//! Elsewhere: AC-03 (layering tests), AC-15.b and the crate halves of AC-12–AC-14
//! (plugin crate `runtime::`), AC-19.c (`plugins_host` runner test: no `tracing`
//! subscriber here), AC-24 (CLI suite), AC-29.f (`plugins_store` runner test), AC-30
//! (app suite), AC-31–AC-36 (UI and fidelity), AC-38 (gate).

mod auth;
mod codes;
mod demo;
mod host;
mod kinds;
mod manifest;
mod model;
mod runtime;
mod store;
mod support;
