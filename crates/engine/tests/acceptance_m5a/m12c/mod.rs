//! Acceptance of the engine side of the assistant agent, black-box through the public
//! API (`sendrook_model` agent types, `EngineError` codes and `errors.ftl`,
//! `AiService::{with_tools, ai_prepare_from, ai_send_from, ai_continue, conversation_end,
//! forget_origin}`, `sendrook_ai::{wire, prompt}`) on machines E/E2, tool fake T,
//! services A/A0 and provider F of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12c::`.
//!
//! Modules: `codes` (agent types and error codes), `wire` (provider bodies and replies
//! end to end), `rounds` (tool rounds, events and masking), `limits` (round, call and
//! size caps), `cancel` (cancelling a round), `binding` (previews bound to their
//! conversation, provider switches and one-shot questions).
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
