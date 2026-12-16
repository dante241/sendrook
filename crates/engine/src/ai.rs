//! The assistant: checks of the provider settings, the store of previews (exactly
//! what a send transmits) and the reply stream.
#![expect(
    unused_variables,
    reason = "skeleton: the bodies come with the implementation"
)]

pub mod output;
pub mod prompt;
pub mod wire;

mod artifacts;
pub(crate) mod context;
mod models;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use sendrook_model::{AiAsk, AiEvent, AiPreview, AiSettings, Id, Request, RequestDraft};
use tokio::sync::mpsc;

use crate::{CancellationToken, Engine, EngineError};

/// Bytes of a response body a question may include.
pub const AI_BODY_LIMIT: usize = 32_768;
/// Bytes of a provider error body read for its message.
pub const AI_ERROR_BODY_LIMIT: usize = 65_536;
/// Characters of a provider error message kept.
pub const AI_MESSAGE_LIMIT: usize = 512;
/// Previews kept; the oldest goes first.
pub const AI_PREVIEWS_MAX: usize = 16;
/// Bytes of one NDJSON line of a reply stream.
pub const AI_NDJSON_LINE_LIMIT: usize = 1_048_576;
/// Artifacts parsed from one reply.
pub const AI_ARTIFACTS_MAX: usize = 5;
/// Assertion rows of one artifact.
pub const AI_ASSERTIONS_MAX: usize = 50;
/// `max_tokens` of a question.
pub const AI_MAX_TOKENS: u32 = 4096;
/// `anthropic-version` header of the Anthropic wire (gateway and anthropic kinds).
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Time and size limits of one assistant send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiLimits {
    /// Until the response head arrives.
    pub head_ms: u64,
    /// Of the whole reply.
    pub total_ms: u64,
    /// Reply text kept; the rest is cut with `ai.reply_truncated`.
    pub reply_bytes: usize,
    /// How long a preview can be sent.
    pub preview_ttl_ms: u64,
}

impl Default for AiLimits {
    fn default() -> Self {
        Self {
            head_ms: 60_000,
            total_ms: 600_000,
            reply_bytes: 262_144,
            preview_ttl_ms: 600_000,
        }
    }
}

/// A prepared preview with the settings it was prepared from.
#[expect(dead_code, reason = "skeleton: stored by prepare, taken by send")]
pub(crate) struct StoredPreview {
    pub(crate) preview: AiPreview,
    /// Response the question was about (the dry run of assertions uses it).
    pub(crate) snapshot_id: Option<Id>,
    /// Settings at prepare time; a send under other settings is refused.
    pub(crate) settings: AiSettings,
    pub(crate) at: Instant,
}

/// Assistant state of an engine: the previews not sent yet.
#[derive(Default)]
pub struct AiState {
    #[expect(dead_code, reason = "skeleton: filled by prepare, drained by send")]
    pub(crate) previews: Mutex<VecDeque<StoredPreview>>,
}

impl Engine {
    /// Checks the settings and the question, builds the masked context and stores
    /// the preview of exactly what [`Engine::ai_send`] transmits; no network IO.
    pub async fn ai_prepare(&self, ask: AiAsk) -> Result<AiPreview, EngineError> {
        todo!()
    }

    /// Sends the stored preview `preview_id` and streams the reply into `events`;
    /// once the request is on the wire exactly one ending event (`Done`, `Failed`,
    /// `Cancelled`) is sent.
    pub async fn ai_send(
        &self,
        preview_id: &str,
        events: mpsc::Sender<AiEvent>,
        cancel: CancellationToken,
    ) -> Result<(), EngineError> {
        todo!()
    }

    /// Opens `request` as a new unsaved draft (never sent by itself).
    pub async fn open_unsaved(
        &self,
        request: Request,
        parent: Option<Id>,
    ) -> Result<RequestDraft, EngineError> {
        todo!()
    }
}
