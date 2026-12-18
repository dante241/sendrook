//! The assistant: checks of the provider settings, the store of previews (exactly
//! what a send transmits) and the reply stream.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod agent;
pub mod output;
pub mod prompt;
pub mod wire;

mod artifacts;
pub(crate) mod context;
mod models;

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use sendrook_http::sse::{Parser as SseParser, SseEvent};
use sendrook_http::{HttpError, ProxyResolver, ProxyRoute, SendOptions, send_streaming};
use sendrook_model::{
    AiAsk, AiAuthScheme, AiEvent, AiPreview, AiProvider, AiResult, AiSettings, Diagnostic,
    ErrorInfo, HeaderOrigin, HeaderOriginKind, Id, RawLang, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedRequest, UserSettings, WireAuth,
};
use tokio::sync::mpsc;

use sendrook_engine::console_redact::MASK;
use sendrook_engine::{CancellationToken, Engine, EngineError, WeakEngine};
use wire::{AiChunk, NdjsonSplitter};

pub use agent::{
    AI_AGENT_ROUNDS_MAX, AI_CONVERSATION_BYTES, AI_CONVERSATIONS_MAX, AI_TOOL_ARGS_LIMIT,
    AI_TOOL_CALLS_MAX, AI_TOOL_RESULT_LIMIT,
};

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
        for (name, value) in &settings.gateway.custom_headers {
            wire::check_header(name, value)?;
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

/// A prepared preview with the engine and settings it was prepared with.
pub(crate) struct StoredPreview {
    pub(crate) preview: AiPreview,
    /// Engine (window) that prepared it; only that engine may send it.
    pub(crate) owner: WeakEngine,
    /// Response the question was about (the dry run of assertions uses it).
    pub(crate) snapshot_id: Option<Id>,
    /// Settings at prepare time; a send under other settings is refused.
    pub(crate) settings: AiSettings,
    pub(crate) at: Instant,
    /// The conversation round it renders; `None` outside agent mode.
    pub(crate) bound: Option<agent::Bound>,
}

/// The kind, default model and endpoint a prepare checked, with the settings they
/// come from.
pub(crate) struct Prepared {
    pub(crate) provider: AiProvider,
    pub(crate) model: String,
    pub(crate) endpoint: String,
    pub(crate) settings: AiSettings,
}

impl Prepared {
    /// The preview of `body_text`, its headers as sent with the key masked; outside
    /// agent mode until the caller binds it to a conversation.
    pub(crate) fn preview(
        &self,
        context_text: String,
        body_text: String,
        masked_count: u32,
    ) -> AiPreview {
        let key = self.provider.needs_key().then_some(MASK);
        let headers = sent_headers(&ai_request(
            "POST",
            &self.endpoint,
            wire::headers(
                self.provider,
                key,
                self.settings.gateway.auth_scheme,
                &self.settings.gateway.custom_headers,
            ),
            Some(body_text.clone()),
            0,
        ));
        AiPreview {
            preview_id: Id::new().to_string(),
            provider: self.provider,
            model: self.model.clone(),
            endpoint: self.endpoint.clone(),
            headers,
            context_text,
            bytes: body_text.len() as u64,
            body_text,
            masked_count,
            conversation_id: None,
            round: 0,
            appended_text: String::new(),
        }
    }
}

/// The assistant: its limits and the previews not sent yet. The composition root
/// builds one with [`AiService::new`]; every call takes the engine it runs against.
/// Previews belong to the engine that prepared them: another engine sees
/// `ai.preview_expired`, and each engine keeps its own [`AI_PREVIEWS_MAX`] newest.
pub struct AiService {
    limits: AiLimits,
    previews: Mutex<VecDeque<StoredPreview>>,
    tools: Option<Arc<dyn sendrook_mcp::server::Tools>>,
    conversations: Mutex<Vec<agent::Conversation>>,
}

impl AiService {
    /// An assistant with `limits`, no preview and no tools.
    pub fn new(limits: AiLimits) -> AiService {
        AiService {
            limits,
            previews: Mutex::default(),
            tools: None,
            conversations: Mutex::default(),
        }
    }

    /// The same assistant, offering `tools` to the agent.
    pub fn with_tools(self, tools: Arc<dyn sendrook_mcp::server::Tools>) -> Self {
        AiService {
            tools: Some(tools),
            ..self
        }
    }

    /// [`AiService::ai_prepare_from`] without a window label.
    pub async fn ai_prepare(&self, engine: &Engine, ask: AiAsk) -> Result<AiPreview, EngineError> {
        self.ai_prepare_from(engine, ask, None).await
    }

    /// Checks the settings and the question, builds the masked context and stores
    /// the preview of exactly what [`AiService::ai_send`] transmits; no network IO.
    /// `origin` is the label of the window asking; an agent question belongs to the
    /// conversations of that window.
    pub async fn ai_prepare_from(
        &self,
        engine: &Engine,
        ask: AiAsk,
        origin: Option<String>,
    ) -> Result<AiPreview, EngineError> {
        let settings = engine.user_settings_snapshot().settings.ai;
        let provider = settings.provider.ok_or(EngineError::AiDisabled)?;
        let model = check_model(&settings, provider)?;
        if ask.question.trim().is_empty() {
            return Err(EngineError::AiQuestionEmpty);
        }
        let endpoint = check_endpoint(&settings, provider)?;
        if ask.agent {
            let target = Prepared {
                provider,
                model,
                endpoint,
                settings,
            };
            return self.agent_prepare(engine, ask, origin, target).await;
        }
        let (context_text, masked_count) = context::build(engine, &ask).await?;
        let body_text = wire::body(
            provider,
            &model,
            &prompt::system(&ask.locale),
            &prompt::user(&context_text, &ask.question),
            AI_MAX_TOKENS,
        );
        let target = Prepared {
            provider,
            model,
            endpoint,
            settings,
        };
        let preview = target.preview(context_text, body_text, masked_count);
        Ok(self.store_preview(engine, preview, ask.snapshot_id, target.settings, None))
    }

    /// Stores `preview` of `engine` (prepared under `settings`) and returns it; the
    /// oldest preview of the engine goes past [`AI_PREVIEWS_MAX`].
    pub(crate) fn store_preview(
        &self,
        engine: &Engine,
        preview: AiPreview,
        snapshot_id: Option<Id>,
        settings: AiSettings,
        bound: Option<agent::Bound>,
    ) -> AiPreview {
        let stored = StoredPreview {
            preview: preview.clone(),
            owner: engine.downgrade(),
            snapshot_id,
            settings,
            at: Instant::now(),
            bound,
        };
        let ttl = Duration::from_millis(self.limits.preview_ttl_ms);
        let mut previews = self.previews.lock().unwrap_or_else(|e| e.into_inner());
        // Expired previews go first, so those of closed windows do not pile up.
        previews.retain(|p| p.at.elapsed() <= ttl);
        previews.push_back(stored);
        if previews.iter().filter(|p| p.owner.is(engine)).count() > AI_PREVIEWS_MAX
            && let Some(oldest) = previews.iter().position(|p| p.owner.is(engine))
        {
            previews.remove(oldest);
        }
        preview
    }

    /// Sends the stored preview `preview_id` and streams the reply into `events`;
    /// once the request is on the wire exactly one ending event (`Done`, `Failed`,
    /// `Cancelled`, `AwaitingContinue`) is sent and the result is `Ok(())`. Before
    /// that, `Err` with `ai.preview_expired`, `ai.key_missing` or
    /// `engine.no_workspace`.
    pub async fn ai_send(
        &self,
        engine: &Engine,
        preview_id: &str,
        events: mpsc::Sender<AiEvent>,
        cancel: CancellationToken,
    ) -> Result<(), EngineError> {
        self.ai_send_from(engine, preview_id, None, events, cancel)
            .await
    }

    /// [`AiService::ai_send`] from the window labelled `origin`. A preview of an
    /// agent round is `ai.preview_expired` once its conversation is gone or has moved
    /// on, or when `origin` is not the conversation's window.
    pub async fn ai_send_from(
        &self,
        engine: &Engine,
        preview_id: &str,
        origin: Option<String>,
        events: mpsc::Sender<AiEvent>,
        cancel: CancellationToken,
    ) -> Result<(), EngineError> {
        let user = engine.user_settings();
        let StoredPreview {
            preview,
            snapshot_id,
            bound,
            ..
        } = self.take_preview(engine, preview_id, &user.ai)?;
        if let Some(bound) = &bound {
            self.check_bound(engine, origin.as_deref(), bound)?;
        }
        let provider = preview.provider;
        let key = ai_api_key(engine, provider).await?;
        let limits = self.limits;
        let headers = wire::headers(
            provider,
            key.as_deref(),
            user.ai.gateway.auth_scheme,
            &user.ai.gateway.custom_headers,
        );
        let request = ai_request(
            "POST",
            &preview.endpoint,
            headers,
            Some(preview.body_text.clone()),
            limits.head_ms,
        );
        let opts = ai_transport(engine, &user, &preview.endpoint).await?;
        let started = Instant::now();
        let reply = Reply {
            provider,
            model: &preview.model,
            key: key.as_deref(),
            endpoint: &preview.endpoint,
            limits,
            idle: Duration::from_secs(user.ai.stream_idle_timeout_sec),
            events: &events,
            calls: Mutex::default(),
            agent: bound.is_some(),
        };
        let (end, status) = reply.read(&request, &opts, &cancel).await;
        let calls = reply.calls.into_inner().unwrap_or_else(|e| e.into_inner());
        let end = match (end, bound) {
            (AiEvent::Done { result }, Some(bound)) if !calls.is_empty() => {
                let round = agent::Round {
                    engine,
                    origin: origin.as_deref(),
                    events: &events,
                    cancel: &cancel,
                };
                self.run_tools(round, bound, result.text, calls).await
            }
            (AiEvent::Done { mut result }, bound) => {
                if let Some(bound) = bound {
                    self.keep_reply(bound, &result.text);
                }
                artifacts::finish(engine, &mut result, snapshot_id).await;
                AiEvent::Done { result }
            }
            (end, _) => end,
        };
        let code = match &end {
            AiEvent::Done { .. } => "done",
            AiEvent::Cancelled { .. } => "cancelled",
            AiEvent::Failed { error } => error.code.as_str(),
            AiEvent::AwaitingContinue { .. } => "awaiting_continue",
            AiEvent::Delta { .. } => unreachable!("a delta never ends a reply"),
            AiEvent::ToolCall { .. } | AiEvent::ToolResult { .. } => {
                unreachable!("a tool event never ends a reply")
            }
        };
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            provider = provider.as_str(),
            status,
            bytes = preview.bytes,
            ms,
            code,
            "assistant send"
        );
        // A receiver that is gone has nobody left to tell.
        let _ = events.send(end).await;
        Ok(())
    }

    /// Removes preview `preview_id` of `engine` from the store; `ai.preview_expired` when
    /// it is not there, prepared by another engine, older than the preview TTL, or
    /// prepared under other target settings.
    fn take_preview(
        &self,
        engine: &Engine,
        preview_id: &str,
        current: &AiSettings,
    ) -> Result<StoredPreview, EngineError> {
        let stored = {
            let mut previews = self.previews.lock().unwrap_or_else(|e| e.into_inner());
            let at = (previews.iter())
                .position(|p| p.preview.preview_id == preview_id && p.owner.is(engine))
                .ok_or(EngineError::AiPreviewExpired)?;
            previews.remove(at).ok_or(EngineError::AiPreviewExpired)?
        };
        let ttl = Duration::from_millis(self.limits.preview_ttl_ms);
        if stored.at.elapsed() > ttl || target(&stored.settings) != target(current) {
            return Err(EngineError::AiPreviewExpired);
        }
        Ok(stored)
    }

    /// Whether a non-empty API key is saved for `provider`; never the key itself.
    /// Ollama takes no key (`false`); a store that cannot be read counts as no key.
    pub async fn ai_key_state(
        &self,
        engine: &Engine,
        provider: AiProvider,
    ) -> Result<bool, EngineError> {
        if !provider.needs_key() {
            require_workspace(engine).await?;
            return Ok(false);
        }
        match engine.ai_api_key(provider).await {
            Ok(value) => Ok(value.is_some_and(|v| !v.is_empty())),
            Err(e @ (EngineError::NoWorkspace | EngineError::Internal(_))) => Err(e),
            Err(_) => Ok(false),
        }
    }
}

/// `engine.no_workspace` when no workspace is open.
async fn require_workspace(engine: &Engine) -> Result<(), EngineError> {
    match engine.session_workspace().await {
        Some(_) => Ok(()),
        None => Err(EngineError::NoWorkspace),
    }
}

/// The saved API key of `provider` (`None` for a kind without key), read on the
/// blocking pool; a missing, empty or unreadable key is `ai.key_missing`.
pub(crate) async fn ai_api_key(
    engine: &Engine,
    provider: AiProvider,
) -> Result<Option<String>, EngineError> {
    if !provider.needs_key() {
        require_workspace(engine).await?;
        return Ok(None);
    }
    match engine.ai_api_key(provider).await {
        Ok(Some(value)) if !value.is_empty() => Ok(Some(value)),
        Err(e @ (EngineError::NoWorkspace | EngineError::Internal(_))) => Err(e),
        _ => Err(EngineError::AiKeyMissing {
            provider: provider.as_str().to_owned(),
        }),
    }
}

/// Transport of an assistant call to `endpoint`: the user's network settings without
/// a cookie jar; a loopback host is reached directly, never through a proxy.
pub(crate) async fn ai_transport(
    engine: &Engine,
    user: &UserSettings,
    endpoint: &str,
) -> Result<SendOptions, EngineError> {
    let mut opts = engine.send_options_for(user).await?;
    opts.cookies = None;
    if url::Url::parse(endpoint).is_ok_and(|u| is_loopback(&u)) {
        opts.proxy = Some(Arc::new(Direct));
    }
    Ok(opts)
}

/// The settings a preview depends on: kind, default model, base URL, gateway scheme and
/// custom headers.
type Target<'a> = (
    Option<AiProvider>,
    Option<&'a str>,
    Option<&'a str>,
    AiAuthScheme,
    &'a BTreeMap<String, String>,
);

fn target(s: &AiSettings) -> Target<'_> {
    let model = s
        .provider
        .and_then(|p| s.models(p).first())
        .map(|m| m.trim());
    (
        s.provider,
        model,
        s.provider.and_then(|p| s.base_url(p)),
        s.gateway.auth_scheme,
        &s.gateway.custom_headers,
    )
}

/// Every header `request` goes out with, in wire order: the transport headers the HTTP
/// layer adds (`Host`, `User-Agent`, `Content-Length`…) and then its own.
fn sent_headers(request: &ResolvedRequest) -> Vec<(String, String)> {
    let auto = (sendrook_http::auto_headers(request).into_iter())
        .filter(|row| !row.disabled && !row.overridden)
        .filter_map(|row| Some((row.name, row.value?)));
    let own = (request.headers.iter()).map(|h| (h.name.clone(), h.value.clone()));
    auto.chain(own).collect()
}

/// An assistant request: `headers` as given (no auth layer) plus `Accept-Encoding:
/// identity` unless they name one, a JSON body when there is one, the head awaited at
/// most `head_ms`, redirects not followed, TLS always checked, no proxy of its own.
/// Replies are never decompressed, and the explicit row makes the headers the same
/// whether the HTTP layer sends the request as a stream or not.
pub(crate) fn ai_request(
    method: &str,
    url: &str,
    mut headers: Vec<(String, String)>,
    body: Option<String>,
    head_ms: u64,
) -> ResolvedRequest {
    if !(headers.iter()).any(|(name, _)| name.eq_ignore_ascii_case("accept-encoding")) {
        headers.push(("Accept-Encoding".to_owned(), "identity".to_owned()));
    }
    let mut settings = RequestSettings::default().effective();
    settings.timeout_ms = head_ms;
    settings.follow_redirects = false;
    settings.max_redirects = 0;
    settings.verify_tls = true;
    settings.proxy = None;
    settings.client_cert = None;
    settings.decompress = false;
    ResolvedRequest {
        method: method.to_owned(),
        url: url.to_owned(),
        params: vec![],
        headers: (headers.into_iter())
            .map(|(name, value)| ResolvedHeader {
                name,
                value,
                origin: HeaderOrigin {
                    kind: HeaderOriginKind::Request,
                    id: None,
                    name: None,
                },
            })
            .collect(),
        disabled_auto_headers: vec![],
        body: match body {
            Some(text) => ResolvedBody::Raw {
                lang: RawLang::Json,
                text,
            },
            None => ResolvedBody::None,
        },
        settings,
        auth: WireAuth::None,
    }
}

/// Routes every URL straight to its origin.
#[derive(Debug)]
struct Direct;

impl ProxyResolver for Direct {
    fn route<'a>(
        &'a self,
        _: &'a url::Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>> {
        Box::pin(std::future::ready(Ok(vec![ProxyRoute::Direct])))
    }
}

/// Why reading a reply stopped before its end.
enum Stop {
    Cancelled,
    Idle,
    Total,
    Broken(HttpError),
}

/// Splits a reply body into chunks by the wire of its kind.
enum Decoder {
    Sse(AiProvider, SseParser),
    Ndjson(NdjsonSplitter),
}

impl Decoder {
    fn new(provider: AiProvider) -> Self {
        match provider {
            AiProvider::Ollama => Self::Ndjson(NdjsonSplitter::default()),
            _ => Self::Sse(provider, SseParser::new()),
        }
    }

    /// The chunks `bytes` completes; `Err` when a line or event exceeds its limit.
    fn push(&mut self, bytes: &[u8]) -> Result<Vec<AiChunk>, ()> {
        match self {
            Self::Ndjson(splitter) => Ok((splitter.push(bytes)?.iter())
                .flat_map(|line| wire::agent::decode_ndjson(line))
                .collect()),
            Self::Sse(provider, parser) => {
                let mut chunks = Vec::new();
                for event in parser.push(bytes) {
                    match event {
                        // The parser names an unnamed event `message`; the wire then
                        // reads the kind from the data.
                        SseEvent::Event { event, data, .. } => {
                            let name = if event == "message" { "" } else { &event };
                            chunks.extend(wire::agent::decode_sse(*provider, name, &data));
                        }
                        SseEvent::TooLarge(_) => return Err(()),
                        SseEvent::Comment(_) | SseEvent::Retry(_) => {}
                    }
                }
                Ok(chunks)
            }
        }
    }

    /// The chunks of an unterminated last line.
    fn finish(self) -> Vec<AiChunk> {
        match self {
            Self::Ndjson(splitter) => (splitter.finish())
                .map(|line| wire::agent::decode_ndjson(&line))
                .unwrap_or_default(),
            Self::Sse(..) => Vec::new(),
        }
    }
}

/// A tool call of a reply as it streams in: `index` of its wire, `args` as text.
pub(crate) struct PendingCall {
    index: usize,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) args: String,
}

/// One reply being read.
struct Reply<'a> {
    provider: AiProvider,
    model: &'a str,
    key: Option<&'a str>,
    endpoint: &'a str,
    limits: AiLimits,
    idle: Duration,
    events: &'a mpsc::Sender<AiEvent>,
    /// The tool calls of the reply, in order.
    calls: Mutex<Vec<PendingCall>>,
    /// A round of an agent conversation (its request offers tools).
    agent: bool,
}

impl Reply<'_> {
    /// Sends `request` and reads the reply; the ending event and the response status
    /// (0 without a response). The connection is closed when this returns.
    async fn read(
        &self,
        request: &ResolvedRequest,
        opts: &SendOptions,
        cancel: &CancellationToken,
    ) -> (AiEvent, u16) {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(self.limits.total_ms);
        let conn = cancel.child_token();
        let _close = conn.clone().drop_guard();
        let head = tokio::time::timeout_at(deadline, send_streaming(request, opts, conn)).await;
        let mut streamed = match head {
            Err(_) => return (self.stop(Stop::Total, ""), 0),
            Ok(Err(HttpError::Cancelled)) => return (self.stop(Stop::Cancelled, ""), 0),
            Ok(Err(HttpError::Timeout(_))) => {
                let secs = secs(self.limits.head_ms);
                return (
                    failed(&EngineError::AiTimeout {
                        phase: "head".into(),
                        secs,
                    }),
                    0,
                );
            }
            Ok(Err(e)) => return (self.stop(Stop::Broken(e), ""), 0),
            Ok(Ok(streamed)) => streamed,
        };
        let status = streamed.head.status;
        let chunks = &mut streamed.chunks;
        if !(200..300).contains(&status) {
            let mut body = Vec::new();
            while body.len() < AI_ERROR_BODY_LIMIT {
                match self.next(chunks, cancel, deadline).await {
                    Ok(Some(bytes)) => body.extend_from_slice(&bytes),
                    Ok(None) => break,
                    Err(stop) => return (self.stop(stop, ""), status),
                }
            }
            body.truncate(AI_ERROR_BODY_LIMIT);
            let retry_after = (streamed.head.headers.iter())
                .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
                .map(|(_, value)| value.as_str());
            let e = match wire::status_error(
                self.provider,
                status,
                retry_after,
                &body,
                self.model,
                self.key,
            ) {
                // A model that takes no tools refuses an agent round with a 400
                // naming them.
                EngineError::AiProviderError { message, .. }
                    if self.agent && status == 400 && message.to_lowercase().contains("tool") =>
                {
                    EngineError::AiToolsUnsupported {
                        model: self.model.to_owned(),
                    }
                }
                e => e,
            };
            return (failed(&e), status);
        }
        let mut text = String::new();
        let mut decoder = Decoder::new(self.provider);
        loop {
            let bytes = match self.next(chunks, cancel, deadline).await {
                Ok(Some(bytes)) => bytes,
                Ok(None) => break,
                Err(stop) => return (self.stop(stop, &text), status),
            };
            let Ok(got) = decoder.push(&bytes) else {
                let e = EngineError::AiProviderError {
                    status: status.to_string(),
                    message: "a reply line is over the size limit".into(),
                };
                return (failed(&e), status);
            };
            for chunk in got {
                if let Some(end) = self.take(chunk, &mut text, status).await {
                    return (end, status);
                }
            }
        }
        for chunk in decoder.finish() {
            if let Some(end) = self.take(chunk, &mut text, status).await {
                return (end, status);
            }
        }
        (done(text, vec![]), status)
    }

    /// Applies `chunk` to the reply `text`: a delta is streamed (cut at the reply
    /// limit, which ends the reply); `Some` once the reply is over.
    async fn take(&self, chunk: AiChunk, text: &mut String, status: u16) -> Option<AiEvent> {
        match chunk {
            AiChunk::Delta(delta) => {
                let room = self.limits.reply_bytes.saturating_sub(text.len());
                let mut cut = room.min(delta.len());
                while !delta.is_char_boundary(cut) {
                    cut -= 1;
                }
                let kept = &delta[..cut];
                if !kept.is_empty() {
                    text.push_str(kept);
                    let event = AiEvent::Delta {
                        text: kept.to_owned(),
                    };
                    // A receiver that is gone has nobody left to tell.
                    let _ = self.events.send(event).await;
                }
                (cut < delta.len()).then(|| {
                    let warning = Diagnostic::new(
                        "ai.reply_truncated",
                        "The reply was cut at the size limit.",
                    );
                    done(std::mem::take(text), vec![warning])
                })
            }
            AiChunk::Done => Some(done(std::mem::take(text), vec![])),
            AiChunk::ToolStart { index, id, name } => {
                let mut calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
                // Ollama numbers the calls of each line from 0: every start is new.
                if self.provider == AiProvider::Ollama || !calls.iter().any(|c| c.index == index) {
                    calls.push(PendingCall {
                        index,
                        id,
                        name,
                        args: String::new(),
                    });
                }
                None
            }
            AiChunk::ToolArgs { index, part } => {
                let mut calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
                let call = if self.provider == AiProvider::Ollama {
                    calls.last_mut()
                } else {
                    calls.iter_mut().rev().find(|c| c.index == index)
                };
                if let Some(call) = call {
                    call.args.push_str(&part);
                }
                None
            }
            AiChunk::ProviderError { message } => {
                let e = wire::status_error(
                    self.provider,
                    status,
                    None,
                    message.as_bytes(),
                    self.model,
                    self.key,
                );
                Some(failed(&e))
            }
        }
    }

    /// The next piece of body; `Ok(None)` at its end.
    async fn next(
        &self,
        chunks: &mut mpsc::Receiver<Result<Bytes, HttpError>>,
        cancel: &CancellationToken,
        deadline: tokio::time::Instant,
    ) -> Result<Option<Bytes>, Stop> {
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(Stop::Cancelled),
            () = tokio::time::sleep_until(deadline) => Err(Stop::Total),
            () = tokio::time::sleep(self.idle) => Err(Stop::Idle),
            got = chunks.recv() => match got {
                None => Ok(None),
                Some(Ok(bytes)) => Ok(Some(bytes)),
                Some(Err(e)) => Err(Stop::Broken(e)),
            },
        }
    }

    /// The ending event of a reply stopped early with `text` received so far.
    fn stop(&self, stop: Stop, text: &str) -> AiEvent {
        let e = match stop {
            Stop::Cancelled => {
                return AiEvent::Cancelled {
                    text: text.to_owned(),
                };
            }
            Stop::Idle => EngineError::AiTimeout {
                phase: "idle".into(),
                secs: self.idle.as_secs().to_string(),
            },
            Stop::Total => EngineError::AiTimeout {
                phase: "total".into(),
                secs: secs(self.limits.total_ms),
            },
            Stop::Broken(e) => EngineError::AiUnreachable {
                endpoint: self.endpoint.to_owned(),
                cause: e.code().to_owned(),
            },
        };
        failed(&e)
    }
}

/// `ms` as whole seconds, rounded up.
fn secs(ms: u64) -> String {
    ms.div_ceil(1000).to_string()
}

fn failed(e: &EngineError) -> AiEvent {
    AiEvent::Failed {
        error: ErrorInfo {
            code: e.code().into(),
            message: e.to_string(),
            detail: e.args(),
        },
    }
}

fn done(text: String, warnings: Vec<Diagnostic>) -> AiEvent {
    AiEvent::Done {
        result: AiResult {
            segments: output::parse(&text),
            text,
            warnings,
        },
    }
}

#[cfg(test)]
mod tests;
