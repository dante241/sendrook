//! Agent limits: models refusing tools, the round cap, call/args/result sizes,
//! conversation size, cancel and the reply timeouts counted per round only.

mod cancel;
mod sizes;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{CancellationToken, EngineError};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{AiAsk, AiEvent, AiPreview, AiProvider};
use sendrook_test_support::ai::{FakeFormat, FakeProvider, FakeReply, FakeScript};
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};

use super::support::{Fx, QUESTION, TOOL_NAMES, code, fx, prepare, q};

/// What a scripted call does.
enum Act {
    Ok(Value),
    /// Waits for `cx.cancel`, then answers `InvalidParams("cancelled")`.
    WaitCancel,
    /// Sleeps `ms`, then answers `Ok`.
    Sleep(u64, Value),
}

/// Tools T: scripted per tool name, `{"ok":true}` once a script is empty.
#[derive(Default)]
struct LimTools {
    script: Mutex<HashMap<String, VecDeque<Act>>>,
    names: Mutex<Vec<String>>,
    /// Signalled when a `WaitCancel` starts waiting.
    waiting: Notify,
    cancel_seen: AtomicBool,
}

impl LimTools {
    fn then(&self, name: &str, act: Act) {
        let mut script = self.script.lock().unwrap();
        script.entry(name.to_owned()).or_default().push_back(act);
    }

    fn names(&self) -> Vec<String> {
        self.names.lock().unwrap().clone()
    }

    /// `calls()`: how many times `call` ran.
    fn calls(&self) -> usize {
        self.names.lock().unwrap().len()
    }
}

impl Tools for LimTools {
    fn list(&self) -> Vec<ToolDef> {
        (TOOL_NAMES.iter())
            .map(|name| ToolDef {
                name: (*name).to_owned(),
                title: format!("T {name}"),
                description: format!("D {name}"),
                input_schema: json!({"type": "object", "properties":
                    {"workspace": {"type": "string"}, "request_id": {"type": "string"}}}),
                output_schema: json!({"type": "object"}),
                annotations: json!({"readOnlyHint": true}),
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        _: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        self.names.lock().unwrap().push(name.to_owned());
        let act = (self.script.lock().unwrap().get_mut(name)).and_then(VecDeque::pop_front);
        let act = act.unwrap_or(Act::Ok(json!({"ok": true})));
        Box::pin(async move {
            let structured = match act {
                Act::Ok(v) => v,
                Act::Sleep(ms, v) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    v
                }
                Act::WaitCancel => {
                    self.waiting.notify_one();
                    cx.cancel.cancelled().await;
                    self.cancel_seen.store(true, Ordering::SeqCst);
                    return Err(CallError::InvalidParams("cancelled".into()));
                }
            };
            Ok(ToolResult {
                structured,
                is_error: false,
            })
        })
    }
}

fn format_of(provider: AiProvider) -> FakeFormat {
    match provider {
        AiProvider::Gateway | AiProvider::Anthropic => FakeFormat::Anthropic,
        AiProvider::OpenAi => FakeFormat::OpenAi,
        AiProvider::Ollama => FakeFormat::Ollama,
    }
}

/// F's script on `provider` answering `replies`.
fn script(provider: AiProvider, replies: Vec<FakeReply>) -> FakeScript {
    FakeScript {
        format: format_of(provider),
        replies: replies.into(),
        ..FakeScript::default()
    }
}

/// E with a service of `limits` over tools T, kind `provider` aimed at an F of `s`.
async fn rig(provider: AiProvider, limits: AiLimits, s: FakeScript) -> (Fx, Arc<LimTools>) {
    let mut fx = fx(provider, vec![]).await;
    fx.f = FakeProvider::start(s).await;
    fx.m.enable(provider, &fx.f.base_url());
    let t = Arc::new(LimTools::default());
    fx.m.ai = AiService::new(limits).with_tools(t.clone());
    (fx, t)
}

fn tools(calls: &[(&str, &str, &str)]) -> FakeReply {
    FakeReply::Tools {
        text: String::new(),
        calls: (calls.iter())
            .map(|(id, name, args)| ((*id).into(), (*name).into(), (*args).into()))
            .collect(),
    }
}

/// Sends `p` from `"main"`; once `stop_at` holds for an event (after T waits when
/// `wait_tool`), cancels. The result and every event.
async fn send_until(
    fx: &Fx,
    t: &LimTools,
    p: &AiPreview,
    stop_at: impl Fn(&AiEvent) -> bool,
    wait_tool: bool,
) -> (Result<(), EngineError>, Vec<AiEvent>) {
    let (tx, mut rx) = mpsc::channel(256);
    let cancel = CancellationToken::new();
    let sent = fx.m.ai.ai_send_from(
        &fx.m.engine,
        &p.preview_id,
        Some("main".into()),
        tx,
        cancel.clone(),
    );
    let drain = async {
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            if stop_at(&event) {
                if wait_tool {
                    t.waiting.notified().await;
                }
                cancel.cancel();
            }
            events.push(event);
        }
        events
    };
    tokio::join!(sent, drain)
}

/// One send of `p` from `"main"`, never cancelled.
async fn one(fx: &Fx, t: &LimTools, p: &AiPreview) -> Vec<AiEvent> {
    send_until(fx, t, p, |_| false, false).await.1
}

/// Code and detail of a `Failed` last event.
fn failed(events: &[AiEvent]) -> (String, BTreeMap<String, String>) {
    match events.last() {
        Some(AiEvent::Failed { error }) => (error.code.clone(), error.detail.clone()),
        other => panic!("not Failed: {other:?}"),
    }
}

/// Whether `events` hold no `ToolCall` nor `ToolResult`.
fn no_tool_events(events: &[AiEvent]) -> bool {
    !(events.iter()).any(|e| matches!(e, AiEvent::ToolCall { .. } | AiEvent::ToolResult { .. }))
}

fn awaiting(events: &[AiEvent]) -> AiPreview {
    match events.last() {
        Some(AiEvent::AwaitingContinue { next }) => next.clone(),
        other => panic!("not AwaitingContinue: {other:?}"),
    }
}

fn with_id(question: &str, id: &str) -> AiAsk {
    AiAsk {
        conversation_id: Some(id.to_owned()),
        ..q(question)
    }
}

/// Anthropic `tool_result` blocks of the last message of `body`.
fn result_blocks(body: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(body).unwrap();
    let last = v["messages"].as_array().unwrap().last().unwrap().clone();
    (last["content"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter())
    .filter(|b| b["type"] == "tool_result")
    .collect()
}

async fn rejecting(provider: AiProvider, body: &str) -> (Fx, Arc<LimTools>) {
    let s = FakeScript {
        status: 400,
        error_body: Some(body.to_owned()),
        ..script(provider, vec![])
    };
    rig(provider, AiLimits::default(), s).await
}

const NO_TOOLS: &str = r#"{"error":"registry.ollama.ai/library/m1 does not support tools"}"#;

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_a_400_about_tools_is_tools_unsupported() {
    for (provider, body) in [
        (AiProvider::Ollama, NO_TOOLS),
        (
            AiProvider::OpenAi,
            r#"{"error":{"message":"Tools are not enabled"}}"#,
        ),
    ] {
        let (fx, t) = rejecting(provider, body).await;
        let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
        let (c, detail) = failed(&one(&fx, &t, &p).await);
        assert_eq!(c, "ai.tools_unsupported", "{provider:?}");
        assert_eq!(detail.get("model"), Some(&p.model), "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_other_400s_stay_provider_errors() {
    let (fx, t) = rejecting(AiProvider::OpenAi, r#"{"error":{"message":"bad request"}}"#).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let (c, detail) = failed(&one(&fx, &t, &p).await);
    assert_eq!(c, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("400"));

    let body = r#"{"error":{"message":"Tools are not enabled"}}"#;
    let (fx, t) = rejecting(AiProvider::OpenAi, body).await;
    let plain = AiAsk {
        agent: false,
        ..q(QUESTION)
    };
    let p = prepare(&fx.m.ai, &fx.m.engine, plain).await.unwrap();
    assert_eq!(failed(&one(&fx, &t, &p).await).0, "ai.provider_error");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_tools_unsupported_on_the_first_round_keeps_nothing() {
    let (fx, t) = rejecting(AiProvider::Ollama, NO_TOOLS).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p1 = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p1.conversation_id.clone().unwrap();
    assert_eq!(failed(&one(&fx, &t, &p1).await).0, "ai.tools_unsupported");
    let next = ai.ai_continue(e, Some("main"), &id).await;
    assert_eq!(code(next), "ai.conversation_missing");
    let again = prepare(ai, e, with_id(QUESTION, &id)).await.unwrap();
    assert_eq!(again.body_text, p1.body_text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_b_c_the_eighth_round_stops_and_a_new_question_restarts() {
    let ids: Vec<String> = (1..=9).map(|i| format!("c{i}")).collect();
    let replies = (ids.iter())
        .map(|id| tools(&[(id.as_str(), "list_workspaces", "{}")]))
        .collect();
    let s = script(AiProvider::Anthropic, replies);
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p1 = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p1.conversation_id.clone().unwrap();
    let mut p = p1;
    for i in 1..=7 {
        p = awaiting(&one(&fx, &t, &p).await);
        assert_eq!(fx.f.requests().len(), i);
    }
    let events = one(&fx, &t, &p).await;
    assert!(no_tool_events(&events), "{events:?}");
    let (c, detail) = failed(&events);
    assert_eq!(c, "ai.agent_round_limit");
    assert_eq!(detail.get("max").map(String::as_str), Some("8"));
    assert_eq!(fx.f.requests().len(), 8);
    assert_eq!(t.calls(), 7);
    let next = ai.ai_continue(e, Some("main"), &id).await;
    assert_eq!(code(next), "ai.agent_round_limit");

    let p = prepare(ai, e, with_id("and now?", &id)).await.unwrap();
    assert_eq!(p.round, 1);
    let v: Value = serde_json::from_str(&p.body_text).unwrap();
    let blocks: Vec<Value> = (v["messages"].as_array().unwrap().iter())
        .flat_map(|m| m["content"].as_array().cloned().unwrap_or_default())
        .filter(|b| b["type"] == "tool_result" && b["tool_use_id"] == "c8")
        .collect();
    assert_eq!(blocks.len(), 1, "{}", p.body_text);
    assert_eq!(
        blocks[0]["content"],
        r#"{"code":"ai.agent_round_limit","max":8}"#
    );
    assert_eq!(blocks[0]["is_error"], true);
    let events = one(&fx, &t, &p).await;
    let shown = format!("{events:?}");
    assert!(!shown.contains("invalid tool history"), "{shown}");
    assert!(
        !events.iter().any(|e| matches!(e, AiEvent::Failed { .. })),
        "{shown}"
    );
    assert_eq!(fx.f.requests().len(), 9);
}
