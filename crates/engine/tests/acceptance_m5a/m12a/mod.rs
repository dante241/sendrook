//! M12A acceptance of the engine: the assistant, black-box through the public API
//! (`sendrook_model` assistant types, `sendrook_ai::{wire, output, prompt}`,
//! `sendrook_script::check`, `AiService::{ai_prepare, ai_send, ai_key_state, ai_models,
//! ai_test_connection}`, `Engine::open_unsaved`) on machine E, workspace W, server S and provider
//! P of `support.rs` (over `sendrook_test_support::{ai, trace}`).
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–f | `model::ac01_*` |
//! | AC-02.a–c | `codes::ac02_*` |
//! | AC-03.a–f | `engine::ac03_*` |
//! | AC-04.a–f | `engine::ac04_*` |
//! | AC-05.a–f | `wire::ac05_*` |
//! | AC-06.a–d | `wire::ac06_*` |
//! | AC-07.a–c | `wire::ac07_*` |
//! | AC-08.a–e | `engine::ac08_*` |
//! | AC-09.a–e | `context::ac09_*` |
//! | AC-10.a–d | `context::ac10_*` |
//! | AC-11.a–c | `context::ac11_*` |
//! | AC-12.a–d | `engine::ac12_*` |
//! | AC-13.a–d | `wire::ac13_*` |
//! | AC-14.a–f | `engine::ac14_*` |
//! | AC-15.a–d | `artifacts::ac15_*` |
//! | AC-16.a–e | `artifacts::ac16_*` |
//! | AC-17.a–e | `artifacts::ac17_*` |
//! | AC-18.a–e | `artifacts::ac18_*` |
//! | AC-19.a–d | `wire::ac19_*` |
//! | AC-20.a–b | `engine::ac20_*` |
//! | AC-31.a | `demo::ac31_a_describe_open_send_assert` |
//! | AC-33.a–f | `models::ac33_*` |
//! | AC-34.a–e | `models::ac34_*` |
//!
//! Elsewhere: AC-01.c `secret_key` and AC-04 store halves (runner `ai_keys`), AC-09.f
//! (`context::mask_leaks` is crate-private: lib test), AC-21 (app suite), AC-22–AC-30
//! and AC-35 (UI and fidelity), AC-31.b (manual), AC-32 (gate).

mod artifacts;
mod codes;
mod context;
mod demo;
mod engine;
mod model;
mod models;
mod support;
mod wire;
