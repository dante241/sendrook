//! Acceptance of the engine side of the assistant agent, black-box through the public
//! API (`sendrook_model` agent types, `EngineError` codes and `errors.ftl`,
//! `AiService::{with_tools, ai_prepare_from, ai_send_from, ai_continue, conversation_end,
//! forget_origin}`, `sendrook_ai::{wire, prompt}`) on machines E/E2, tool fake T,
//! services A/A0 and provider F of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12c::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–f | `codes::ac01_*` |
//! | AC-02.a–c | `codes::ac02_*` |
//! | AC-04.d, AC-05.d–e, AC-06.d, AC-07.c–d, AC-08.g, AC-09.d | `wire::*` |
//! | AC-10–AC-14, AC-23 | `rounds::*` |
//! | AC-15–AC-18, AC-20 | `limits::*` |
//! | AC-19 | `cancel::*` |
//! | AC-21, AC-22, AC-39.b–c | `binding::*` |
//!
//! Elsewhere: the pure wire, history and prompt clauses (library tests), layering, the
//! app (`app/src-tauri` suite), the UI and the manual checks.

mod binding;
mod cancel;
mod codes;
mod limits;
mod rounds;
mod support;
mod wire;
