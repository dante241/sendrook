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

use sendrook_model::{
    AiAsk, AiEvent, AiPreview, AiProvider, AiSettings, Id, Request, RequestDraft,
};
use tokio::sync::mpsc;

use crate::console_redact::MASK;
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

/// The default model of `provider`: the first configured one (`ai.model_missing`
/// when there is none or it is blank).
pub(crate) fn check_model(
    settings: &AiSettings,
    provider: AiProvider,
) -> Result<String, EngineError> {
    match settings.models(provider).first().map(|m| m.trim()) {
        Some(model) if !model.is_empty() => Ok(model.to_owned()),
        _ => Err(EngineError::AiModelMissing {
            provider: provider.as_str().to_owned(),
        }),
    }
}

/// The chat endpoint of `provider` once its base URL and custom headers pass, in this
/// order: `ai.endpoint_missing` (a gateway without base), `ai.endpoint_invalid` (not an
/// `http`/`https` URL), `ai.endpoint_insecure` (a key over plain `http` to a host other
/// than loopback), `ai.header_invalid` (gateway custom headers, in key order).
pub(crate) fn check_endpoint(
    settings: &AiSettings,
    provider: AiProvider,
) -> Result<String, EngineError> {
    let base = settings.base_url(provider);
    if provider == AiProvider::Gateway && base.is_none() {
        return Err(EngineError::AiEndpointMissing {
            provider: provider.as_str().to_owned(),
        });
    }
    let endpoint = wire::endpoint(provider, base);
    let shown = || base.unwrap_or(&endpoint).to_owned();
    let url = url::Url::parse(&endpoint)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .ok_or_else(|| EngineError::AiEndpointInvalid { url: shown() })?;
    if provider.needs_key() && url.scheme() == "http" && !is_loopback(&url) {
        return Err(EngineError::AiEndpointInsecure { url: shown() });
    }
    if provider == AiProvider::Gateway {
        for name in settings.gateway.custom_headers.keys() {
            wire::check_header_name(name)?;
        }
    }
    Ok(endpoint)
}

/// `127.0.0.0/8`, `::1` or `localhost`.
fn is_loopback(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        None => false,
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
    pub(crate) previews: Mutex<VecDeque<StoredPreview>>,
}

impl Engine {
    /// Checks the settings and the question, builds the masked context and stores
    /// the preview of exactly what [`Engine::ai_send`] transmits; no network IO.
    pub async fn ai_prepare(&self, ask: AiAsk) -> Result<AiPreview, EngineError> {
        let settings = self.user_settings_snapshot().settings.ai;
        let provider = settings.provider.ok_or(EngineError::AiDisabled)?;
        let model = check_model(&settings, provider)?;
        if ask.question.trim().is_empty() {
            return Err(EngineError::AiQuestionEmpty);
        }
        let endpoint = check_endpoint(&settings, provider)?;
        let (context_text, masked_count) = context::build(self, &ask).await?;
        let body_text = wire::body(
            provider,
            &model,
            &prompt::system(&ask.locale),
            &prompt::user(&context_text, &ask.question),
            AI_MAX_TOKENS,
        );
        let key = provider.needs_key().then_some(MASK);
        let headers = wire::headers(
            provider,
            key,
            settings.gateway.auth_scheme,
            &settings.gateway.custom_headers,
        );
        let preview = AiPreview {
            preview_id: Id::new().to_string(),
            provider,
            model,
            endpoint,
            headers,
            context_text,
            bytes: body_text.len() as u64,
            body_text,
            masked_count,
        };
        let stored = StoredPreview {
            preview: preview.clone(),
            snapshot_id: ask.snapshot_id,
            settings,
            at: Instant::now(),
        };
        let mut previews = self.ai.previews.lock().unwrap_or_else(|e| e.into_inner());
        previews.push_back(stored);
        while previews.len() > AI_PREVIEWS_MAX {
            previews.pop_front();
        }
        Ok(preview)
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
