//! The assistant: provider settings, the question, the preview of what is sent, the
//! streamed answer and the artifacts parsed from it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Assertion, Diagnostic, ErrorInfo, Extra, Id, Request, TestResult};

/// Idle timeout of a reply stream when settings give none.
const DEFAULT_IDLE_SECS: u64 = 60;

/// The kind of provider the assistant talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    /// A self-hosted gateway speaking the Anthropic Messages wire.
    Gateway,
    Anthropic,
    /// Any OpenAI-compatible endpoint.
    #[serde(rename = "openai")]
    OpenAi,
    Ollama,
}

impl AiProvider {
    /// The serialized name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gateway => "gateway",
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Ollama => "ollama",
        }
    }

    /// Whether requests carry an API key from the secret store (every kind but Ollama).
    pub fn needs_key(self) -> bool {
        self != Self::Ollama
    }
}

/// How a gateway receives the API key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AiAuthScheme {
    /// `authorization: Bearer <key>`.
    #[default]
    Bearer,
    /// `x-api-key: <key>`.
    XApiKey,
}

/// Settings of the Anthropic, OpenAI-compatible and Ollama kinds; `models[0]` is the
/// model asked.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiEndpoint {
    /// `None` = the kind's public default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Settings of the gateway kind; `models[0]` is the model asked.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiGateway {
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub auth_scheme: AiAuthScheme,
    /// Routing / tenant headers by name; never credentials, shown as is in the preview.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl AiGateway {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl AiEndpoint {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// `UserSettings.ai`: the chosen provider (`None` = assistant off) and every kind's
/// settings, kept when another kind is chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<AiProvider>,
    #[serde(default, skip_serializing_if = "AiGateway::is_default")]
    pub gateway: AiGateway,
    #[serde(default, skip_serializing_if = "AiEndpoint::is_default")]
    pub anthropic: AiEndpoint,
    #[serde(default, skip_serializing_if = "AiEndpoint::is_default")]
    pub openai: AiEndpoint,
    #[serde(default, skip_serializing_if = "AiEndpoint::is_default")]
    pub ollama: AiEndpoint,
    /// Seconds without reply bytes before the stream fails.
    #[serde(default = "default_idle", skip_serializing_if = "is_default_idle")]
    pub stream_idle_timeout_sec: u64,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: None,
            gateway: AiGateway::default(),
            anthropic: AiEndpoint::default(),
            openai: AiEndpoint::default(),
            ollama: AiEndpoint::default(),
            stream_idle_timeout_sec: DEFAULT_IDLE_SECS,
            extra: Extra::new(),
        }
    }
}

impl AiSettings {
    /// Nothing differs from the default (the settings file then has no `ai` key).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The configured base URL of kind `provider`; `None` when unset (gateway: empty).
    pub fn base_url(&self, provider: AiProvider) -> Option<&str> {
        match provider {
            AiProvider::Gateway => {
                Some(self.gateway.base_url.as_str()).filter(|url| !url.is_empty())
            }
            AiProvider::Anthropic => self.anthropic.base_url.as_deref(),
            AiProvider::OpenAi => self.openai.base_url.as_deref(),
            AiProvider::Ollama => self.ollama.base_url.as_deref(),
        }
    }

    /// The configured models of kind `provider`, the default first.
    pub fn models(&self, provider: AiProvider) -> &[String] {
        match provider {
            AiProvider::Gateway => &self.gateway.models,
            AiProvider::Anthropic => &self.anthropic.models,
            AiProvider::OpenAi => &self.openai.models,
            AiProvider::Ollama => &self.ollama.models,
        }
    }
}

fn default_idle() -> u64 {
    DEFAULT_IDLE_SECS
}

fn is_default_idle(secs: &u64) -> bool {
    *secs == DEFAULT_IDLE_SECS
}

/// Models of a provider: listed by the provider and configured in settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiModels {
    pub discovered: Vec<String>,
    pub configured: Vec<String>,
    pub warnings: Vec<Diagnostic>,
}

/// A successful connection test: the model asked and the HTTP status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiConnection {
    pub model: String,
    pub status: u16,
}

/// A question to the assistant and the context it may include.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiAsk {
    pub request_id: Option<Id>,
    pub snapshot_id: Option<Id>,
    pub include_body: bool,
    pub include_error: bool,
    pub question: String,
    /// Language of the reply.
    pub locale: String,
    /// Conversation to continue in agent mode; `None` starts a new one.
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// The assistant may call workspace tools.
    #[serde(default)]
    pub agent: bool,
}

/// Client name of the assistant when it calls workspace tools.
pub const AI_CLIENT: &str = "Sendrook Assistant";

/// Exactly what a send transmits, secrets masked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiPreview {
    pub preview_id: String,
    pub provider: AiProvider,
    pub model: String,
    pub endpoint: String,
    /// Headers in wire order; the key's value is `***`.
    pub headers: Vec<(String, String)>,
    pub context_text: String,
    pub body_text: String,
    pub masked_count: u32,
    pub bytes: u64,
    /// Conversation of an agent turn; `None` outside agent mode.
    #[serde(default)]
    pub conversation_id: Option<String>,
    /// Provider request number within the current question (1…); `0` outside agent mode.
    #[serde(default)]
    pub round: u8,
    /// What this turn adds to the conversation; empty outside agent mode.
    #[serde(default)]
    pub appended_text: String,
}

/// How a tool call of the assistant ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AiToolOutcome {
    Ok,
    Error,
    Denied,
    Timeout,
    Cancelled,
}

/// What an artifact of a reply proposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum AiArtifactKind {
    Request,
    Assertions,
    Test,
}

/// A request, assertion rows or a test script proposed by a reply, checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiArtifact {
    pub kind: AiArtifactKind,
    /// The fenced text as received.
    pub raw: String,
    /// What Copy puts on the clipboard.
    pub copy_text: String,
    pub request: Option<Request>,
    pub assertions: Vec<Assertion>,
    /// Dry run of `assertions` on the response the question was about: one per row,
    /// `None` for a row not evaluated (disabled, or `response_time`, which the response
    /// keeps no timing for); empty without a response.
    pub results: Vec<Option<TestResult>>,
    pub script: Option<String>,
    pub problems: Vec<Diagnostic>,
}

/// One part of a reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiSegment {
    Text {
        text: String,
    },
    Code {
        lang: String,
        text: String,
    },
    /// Boxed: an artifact is far larger than the text variants; serialized the same.
    Artifact(Box<AiArtifact>),
}

/// A finished reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiResult {
    pub text: String,
    pub segments: Vec<AiSegment>,
    pub warnings: Vec<Diagnostic>,
}

/// One event of a reply stream; `Done`, `Failed`, `Cancelled` and `AwaitingContinue` end it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiEvent {
    Delta {
        text: String,
    },
    Done {
        result: AiResult,
    },
    Failed {
        error: ErrorInfo,
    },
    /// `text` = what arrived before the cancel.
    Cancelled {
        text: String,
    },
    /// The model calls a tool; `args` is masked.
    ToolCall {
        call_id: String,
        tool: String,
        args: String,
    },
    /// A tool call finished; `detail` is the content sent back to the model.
    ToolResult {
        call_id: String,
        tool: String,
        outcome: AiToolOutcome,
        code: Option<String>,
        status: Option<u16>,
        detail: String,
    },
    /// The turn ran its tool calls; `next` is the preview of the following turn.
    AwaitingContinue {
        next: AiPreview,
    },
}

#[cfg(test)]
mod tests;
