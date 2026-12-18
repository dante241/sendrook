//! The agent: multi-round conversations kept in memory, per engine and window
//! label, whose provider replies may call the MCP tools.

use std::sync::{Arc, MutexGuard};

use sendrook_engine::leaks::mask_text;
use sendrook_engine::{CancellationToken, Engine, EngineError, WeakEngine};
use sendrook_mcp::server::{CallCx, CallError, ToolResult, Tools};
use sendrook_model::{AI_CLIENT, AiAsk, AiEvent, AiPreview, AiToolOutcome};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{
    AI_MAX_TOKENS, AiService, PendingCall, Prepared, check_endpoint, check_model, context, failed,
    prompt, wire,
};

/// Conversations kept per engine and window label; the oldest goes first.
pub const AI_CONVERSATIONS_MAX: usize = 4;
/// Provider rounds one question may use.
pub const AI_AGENT_ROUNDS_MAX: u8 = 8;
/// Tool calls run from one provider reply.
pub const AI_TOOL_CALLS_MAX: usize = 4;
/// Bytes of the arguments of one tool call.
pub const AI_TOOL_ARGS_LIMIT: usize = 65_536;
/// Bytes of one tool result sent back to the provider.
pub const AI_TOOL_RESULT_LIMIT: usize = 32_768;
/// Bytes of the request body of one conversation round.
pub const AI_CONVERSATION_BYTES: usize = 524_288;

/// One turn of a conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Turn {
    User { text: String },
    Assistant { text: String, calls: Vec<Call> },
    ToolResults(Vec<ToolOutput>),
}

/// A tool call of a provider reply.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: serde_json::Value,
}

/// The result of one tool call, as sent back to the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

/// One conversation: its turns, kept in memory for the engine and window that
/// started it.
pub(crate) struct Conversation {
    id: String,
    owner: WeakEngine,
    origin: Option<String>,
    turns: Vec<Turn>,
    /// Bumped by every change of `turns`; a preview of another revision expires.
    revision: u64,
    /// Provider rounds the current question used.
    rounds: u8,
    /// Reply language of the current question.
    locale: String,
}

impl Conversation {
    fn is(&self, engine: &Engine, origin: Option<&str>) -> bool {
        self.owner.is(engine) && self.origin.as_deref() == origin
    }
}

/// The send a tool phase belongs to: its engine, window, event stream and cancel.
pub(crate) struct Round<'a> {
    pub(crate) engine: &'a Engine,
    pub(crate) origin: Option<&'a str>,
    pub(crate) events: &'a mpsc::Sender<AiEvent>,
    pub(crate) cancel: &'a CancellationToken,
}

/// The conversation round a preview renders.
pub(crate) struct Bound {
    conversation_id: String,
    revision: u64,
    origin: Option<String>,
    /// The user turn the round adds: the first round of a question.
    question: Option<String>,
    round: u8,
    locale: String,
}

impl AiService {
    fn conversations(&self) -> MutexGuard<'_, Vec<Conversation>> {
        self.conversations.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn agent_tools(&self) -> Result<&Arc<dyn Tools>, EngineError> {
        self.tools.as_ref().ok_or(EngineError::AiToolsUnavailable)
    }

    /// The agent path of [`AiService::ai_prepare_from`], after the one-shot checks:
    /// `ai.tools_unavailable`, `ai.conversation_missing`, then the body and
    /// `ai.conversation_too_long`. A new question opens its conversation only once
    /// every check passed; no turn is kept until the round ends.
    pub(crate) async fn agent_prepare(
        &self,
        engine: &Engine,
        ask: AiAsk,
        origin: Option<String>,
        target: Prepared,
    ) -> Result<AiPreview, EngineError> {
        let tools = self.agent_tools()?;
        let (mut turns, revision) = match &ask.conversation_id {
            Some(id) => {
                let all = self.conversations();
                let c = (all.iter())
                    .find(|c| c.id == *id && c.is(engine, origin.as_deref()))
                    .ok_or(EngineError::AiConversationMissing)?;
                (c.turns.clone(), c.revision)
            }
            None => (Vec::new(), 0),
        };
        let (context_text, masked_count) = context::build(engine, &ask).await?;
        let question = prompt::user(&context_text, &ask.question);
        turns.push(Turn::User {
            text: question.clone(),
        });
        let body_text = agent_body(engine, &target, &ask.locale, &turns, tools.as_ref()).await?;
        let conversation_id = match ask.conversation_id {
            Some(id) => id,
            None => self.open(engine, origin.clone(), &ask.locale),
        };
        let mut preview = target.preview(context_text, body_text, masked_count);
        preview.conversation_id = Some(conversation_id.clone());
        preview.round = 1;
        preview.appended_text.clone_from(&question);
        let bound = Bound {
            conversation_id,
            revision,
            origin,
            question: Some(question),
            round: 1,
            locale: ask.locale,
        };
        Ok(self.store_preview(
            engine,
            preview,
            ask.snapshot_id,
            target.settings,
            Some(bound),
        ))
    }

    /// Opens a conversation of (`engine`, `origin`) and returns its id; past
    /// [`AI_CONVERSATIONS_MAX`] the oldest one of that window goes.
    fn open(&self, engine: &Engine, origin: Option<String>, locale: &str) -> String {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let mut all = self.conversations();
        all.push(Conversation {
            id: id.clone(),
            owner: engine.downgrade(),
            origin,
            turns: Vec::new(),
            revision: 0,
            rounds: 0,
            locale: locale.to_owned(),
        });
        let key = all.last().map(|c| c.origin.clone()).unwrap_or_default();
        let mine = |c: &Conversation| c.is(engine, key.as_deref());
        if all.iter().filter(|c| mine(c)).count() > AI_CONVERSATIONS_MAX
            && let Some(oldest) = all.iter().position(mine)
        {
            all.remove(oldest);
        }
        id
    }

    /// `ai.preview_expired` unless the conversation of `bound` is still at its
    /// revision, on `engine`, and `origin` is its window.
    pub(crate) fn check_bound(
        &self,
        engine: &Engine,
        origin: Option<&str>,
        bound: &Bound,
    ) -> Result<(), EngineError> {
        let live = (self.conversations().iter()).any(|c| {
            c.id == bound.conversation_id
                && c.is(engine, bound.origin.as_deref())
                && c.revision == bound.revision
        });
        if live && origin == bound.origin.as_deref() {
            Ok(())
        } else {
            Err(EngineError::AiPreviewExpired)
        }
    }

    /// Keeps a round that ended with a reply and no tool call: the question of its
    /// first round, then the reply.
    pub(crate) fn keep_reply(&self, bound: Bound, text: &str) {
        let mut all = self.conversations();
        let Some(c) = (all.iter_mut())
            .find(|c| c.id == bound.conversation_id && c.revision == bound.revision)
        else {
            return;
        };
        if let Some(question) = bound.question {
            c.turns.push(Turn::User { text: question });
        }
        c.turns.push(Turn::Assistant {
            text: text.to_owned(),
            calls: Vec::new(),
        });
        c.revision += 1;
        c.rounds = bound.round;
        c.locale = bound.locale;
    }

    /// Runs the tool calls of a reply one after another, streaming a `ToolCall`
    /// and a `ToolResult` for each, keeps the question (first round), the reply
    /// and the masked results, and ends with the preview of the next round.
    /// Args over [`AI_TOOL_ARGS_LIMIT`] drop the round; the last allowed round runs
    /// nothing and keeps synthetic results; calls past [`AI_TOOL_CALLS_MAX`] and
    /// those left once cancelled get synthetic results.
    pub(crate) async fn run_tools(
        &self,
        round: Round<'_>,
        bound: Bound,
        text: String,
        pending: Vec<PendingCall>,
    ) -> AiEvent {
        let tools = match self.agent_tools() {
            Ok(tools) => Arc::clone(tools),
            Err(e) => return failed(&e),
        };
        if pending.iter().any(|p| p.args.len() > AI_TOOL_ARGS_LIMIT) {
            return failed(&EngineError::AiToolArgsTooLong {
                limit: AI_TOOL_ARGS_LIMIT,
            });
        }
        // Calls without an id (Ollama) are numbered over the whole conversation.
        let mut numbered = {
            let all = self.conversations();
            let Some(c) = all.iter().find(|c| c.id == bound.conversation_id) else {
                return if round.cancel.is_cancelled() {
                    AiEvent::Cancelled {
                        text: String::new(),
                    }
                } else {
                    failed(&EngineError::AiConversationMissing)
                };
            };
            (c.turns.iter())
                .map(|t| match t {
                    Turn::Assistant { calls, .. } => calls.len(),
                    _ => 0,
                })
                .sum::<usize>()
        };
        let calls: Vec<Call> = (pending.into_iter())
            .map(|p| {
                let id = if p.id.is_empty() {
                    numbered += 1;
                    format!("call_{numbered}")
                } else {
                    p.id
                };
                let args = if p.args.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&p.args).unwrap_or(Value::String(p.args))
                };
                Call {
                    id,
                    name: p.name,
                    args,
                }
            })
            .collect();
        let id = bound.conversation_id.clone();
        if bound.round >= AI_AGENT_ROUNDS_MAX {
            let content = json!({"code": "ai.agent_round_limit", "max": AI_AGENT_ROUNDS_MAX});
            let outputs = (calls.iter())
                .map(|call| tool_output(call, synthetic(content.clone())).0)
                .collect();
            if !self.keep_tools(bound, text, calls, outputs) {
                return failed(&EngineError::AiConversationMissing);
            }
            return failed(&EngineError::AiAgentRoundLimit {
                max: AI_AGENT_ROUNDS_MAX,
            });
        }
        let mut outputs = Vec::with_capacity(calls.len());
        for (i, call) in calls.iter().enumerate() {
            let shown = match &call.args {
                Value::String(raw) => raw.clone(),
                args => args.to_string(),
            };
            let event = AiEvent::ToolCall {
                call_id: call.id.clone(),
                tool: call.name.clone(),
                args: mask_text(&shown).0,
            };
            // A receiver that is gone has nobody left to tell.
            let _ = round.events.send(event).await;
            let cx = CallCx {
                client: AI_CLIENT.to_owned(),
                cancel: round.cancel.child_token(),
                origin: round.origin.map(str::to_owned),
            };
            let got = if round.cancel.is_cancelled() {
                synthetic(json!({"code": "cancelled"}))
            } else if i >= AI_TOOL_CALLS_MAX {
                synthetic(json!({"code": "ai.tool_calls_limit", "max": AI_TOOL_CALLS_MAX}))
            } else {
                tools.call(&call.name, call.args.clone(), cx).await
            };
            let (output, event) = tool_output(call, got);
            let _ = round.events.send(event).await;
            outputs.push(output);
        }
        if !self.keep_tools(bound, text, calls, outputs) {
            // A cancelled stream whose window is gone ends as cancelled, not failed.
            return if round.cancel.is_cancelled() {
                AiEvent::Cancelled {
                    text: String::new(),
                }
            } else {
                failed(&EngineError::AiConversationMissing)
            };
        }
        if round.cancel.is_cancelled() {
            return AiEvent::Cancelled {
                text: String::new(),
            };
        }
        match (self.ai_continue(round.engine, round.origin, &id)).await {
            Ok(next) => AiEvent::AwaitingContinue { next },
            Err(e) => failed(&e),
        }
    }

    /// Keeps a round that ended with tool calls: the question of its first round,
    /// the reply with its calls and their results; `false` once the conversation
    /// is gone or has moved on.
    fn keep_tools(
        &self,
        bound: Bound,
        text: String,
        calls: Vec<Call>,
        outputs: Vec<ToolOutput>,
    ) -> bool {
        let mut all = self.conversations();
        let Some(c) = (all.iter_mut())
            .find(|c| c.id == bound.conversation_id && c.revision == bound.revision)
        else {
            return false;
        };
        if let Some(question) = bound.question {
            c.turns.push(Turn::User { text: question });
        }
        c.turns.push(Turn::Assistant { text, calls });
        c.turns.push(Turn::ToolResults(outputs));
        c.revision += 1;
        c.rounds = bound.round;
        c.locale = bound.locale;
        true
    }

    /// The preview of the next round of conversation `conversation_id` of the
    /// window labelled `origin`, after its tool results; no network IO. Rendered
    /// for the current settings; nothing is kept.
    pub async fn ai_continue(
        &self,
        engine: &Engine,
        origin: Option<&str>,
        conversation_id: &str,
    ) -> Result<AiPreview, EngineError> {
        let settings = engine.user_settings_snapshot().settings.ai;
        let provider = settings.provider.ok_or(EngineError::AiDisabled)?;
        let model = check_model(&settings, provider)?;
        let endpoint = check_endpoint(&settings, provider)?;
        let tools = self.agent_tools()?;
        let (turns, revision, rounds, locale) = {
            let all = self.conversations();
            let c = (all.iter())
                .find(|c| c.id == conversation_id && c.is(engine, origin))
                .ok_or(EngineError::AiConversationMissing)?;
            if !matches!(c.turns.last(), Some(Turn::ToolResults(_))) {
                return Err(EngineError::AiConversationMissing);
            }
            if c.rounds >= AI_AGENT_ROUNDS_MAX {
                return Err(EngineError::AiAgentRoundLimit {
                    max: AI_AGENT_ROUNDS_MAX,
                });
            }
            (c.turns.clone(), c.revision, c.rounds, c.locale.clone())
        };
        let target = Prepared {
            provider,
            model,
            endpoint,
            settings,
        };
        let body_text = agent_body(engine, &target, &locale, &turns, tools.as_ref()).await?;
        let appended_text = match turns.last() {
            Some(Turn::ToolResults(outputs)) => (outputs.iter())
                .map(|o| format!("{}: {}", o.name, o.content))
                .collect::<Vec<_>>()
                .join("\n\n"),
            _ => String::new(),
        };
        let round = rounds + 1;
        let mut preview = target.preview(String::new(), body_text, 0);
        preview.conversation_id = Some(conversation_id.to_owned());
        preview.round = round;
        preview.appended_text = appended_text;
        let bound = Bound {
            conversation_id: conversation_id.to_owned(),
            revision,
            origin: origin.map(str::to_owned),
            question: None,
            round,
            locale,
        };
        Ok(self.store_preview(engine, preview, None, target.settings, Some(bound)))
    }

    /// Drops conversation `conversation_id` of the window labelled `origin`;
    /// `true` when it existed.
    pub fn conversation_end(
        &self,
        engine: &Engine,
        origin: Option<&str>,
        conversation_id: &str,
    ) -> bool {
        let mut all = self.conversations();
        match (all.iter()).position(|c| c.id == conversation_id && c.is(engine, origin)) {
            Some(at) => {
                all.remove(at);
                true
            }
            None => false,
        }
    }

    /// Drops every conversation of the window labelled `label`, on every engine.
    pub fn forget_origin(&self, label: &str) {
        self.conversations()
            .retain(|c| c.origin.as_deref() != Some(label));
    }
}

/// The result of `call` as kept for the provider, and its `ToolResult` event: the
/// structured content (or the synthetic one of a failed call) as compact JSON,
/// masked, then cut at [`AI_TOOL_RESULT_LIMIT`].
fn tool_output(call: &Call, got: Result<ToolResult, CallError>) -> (ToolOutput, AiEvent) {
    let (structured, is_error) = match got {
        Ok(ToolResult {
            structured,
            is_error,
        }) => (structured, is_error),
        Err(CallError::UnknownTool(tool)) => (json!({"code": "unknown_tool", "tool": tool}), true),
        Err(CallError::InvalidParams(message)) if message == "cancelled" => {
            (json!({"code": "cancelled"}), true)
        }
        Err(CallError::InvalidParams(message)) => {
            (json!({"code": "invalid_params", "message": message}), true)
        }
    };
    let code = (is_error)
        .then(|| {
            structured
                .get("code")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .flatten();
    let outcome = match (is_error, code.as_deref()) {
        (false, _) => AiToolOutcome::Ok,
        (true, Some("mcp_server.permission_denied")) => AiToolOutcome::Denied,
        (true, Some("mcp_server.permission_timeout")) => AiToolOutcome::Timeout,
        (true, Some("cancelled")) => AiToolOutcome::Cancelled,
        (true, _) => AiToolOutcome::Error,
    };
    let status = (!is_error)
        .then(|| structured.get("status").and_then(Value::as_u64))
        .flatten()
        .and_then(|s| u16::try_from(s).ok());
    let content = cut(mask_text(&structured.to_string()).0);
    let event = AiEvent::ToolResult {
        call_id: call.id.clone(),
        tool: call.name.clone(),
        outcome,
        code,
        status,
        detail: content.clone(),
    };
    let output = ToolOutput {
        call_id: call.id.clone(),
        name: call.name.clone(),
        content,
        is_error,
    };
    (output, event)
}

/// The error result of a call Sendrook answers itself.
fn synthetic(structured: Value) -> Result<ToolResult, CallError> {
    Ok(ToolResult {
        structured,
        is_error: true,
    })
}

/// `content` cut to at most [`AI_TOOL_RESULT_LIMIT`] bytes on a character boundary,
/// with a mark when cut.
fn cut(mut content: String) -> String {
    if content.len() > AI_TOOL_RESULT_LIMIT {
        let mut at = AI_TOOL_RESULT_LIMIT;
        while !content.is_char_boundary(at) {
            at -= 1;
        }
        content.truncate(at);
        content.push_str("\n[truncated]");
    }
    content
}

/// The body of an agent round: the agent prompt (with the root of the open
/// workspace), `turns` and the tools; `ai.conversation_too_long` past
/// [`AI_CONVERSATION_BYTES`].
async fn agent_body(
    engine: &Engine,
    target: &Prepared,
    locale: &str,
    turns: &[Turn],
    tools: &dyn Tools,
) -> Result<String, EngineError> {
    let root = engine.session_workspace().await.map(|(_, root)| root);
    let system = prompt::agent_system(locale, root.as_deref());
    let body = wire::agent::body(
        target.provider,
        &target.model,
        &system,
        turns,
        &tools.list(),
        AI_MAX_TOKENS,
    );
    if body.len() > AI_CONVERSATION_BYTES {
        return Err(EngineError::AiConversationTooLong {
            limit: AI_CONVERSATION_BYTES,
        });
    }
    Ok(body)
}

#[cfg(test)]
mod tests;
