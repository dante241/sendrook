//! Agent rounds: tools run in order, their events, masking on insert and the
//! preview of the next round.

mod masking;
mod outcome;
mod wires;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use sendrook_ai::{AiLimits, AiService};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{AiEvent, AiPreview, AiProvider};
use sendrook_test_support::ai::FakeReply;
use serde_json::{Value, json};

use super::support::{Fx, QUESTION, TOOL_NAMES, fx, prepare, q, send};

/// Workspace argument of the scripted calls.
const W: &str = "/w";
const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";

/// What a scripted call answers.
enum Act {
    Ok(Value),
    IsError(Value),
    Fail(CallError),
}

/// One call T received.
#[derive(Debug, Clone)]
struct Seen {
    name: String,
    args: Value,
    client: String,
    origin: Option<String>,
}

/// Tools T: scripted answers per tool name, defaults once a script is empty,
/// every call and its start/end recorded.
#[derive(Default)]
struct ScriptTools {
    script: Mutex<HashMap<String, VecDeque<Act>>>,
    seen: Mutex<Vec<Seen>>,
    log: Mutex<Vec<String>>,
}

impl ScriptTools {
    fn then(&self, name: &str, act: Act) {
        let mut script = self.script.lock().unwrap();
        script.entry(name.to_owned()).or_default().push_back(act);
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    fn names(&self) -> Vec<String> {
        self.seen().into_iter().map(|s| s.name).collect()
    }
}

fn default_result(name: &str) -> Option<Value> {
    Some(match name {
        "list_workspaces" => json!({"workspaces": [{"workspace": W, "name": "Shop"}]}),
        "list_collections" => json!({"nodes": [{"id": "r1", "kind": "request", "name": "Login",
            "request_kind": "http", "method": "POST", "url": "{{base}}/login"}]}),
        "get_request" => json!({"name": "Login", "method": "POST", "url": "{{base}}/login",
            "body": format!("{{\"jwt\":\"{JWT}\"}}")}),
        "send_request" => json!({"status": 200, "body": format!("{{\"token\":\"{JWT}\"}}"),
            "truncated": false}),
        _ => return None,
    })
}

impl Tools for ScriptTools {
    fn list(&self) -> Vec<ToolDef> {
        (TOOL_NAMES.iter())
            .map(|name| {
                let mut props = json!({"workspace": {"type": "string"}});
                if *name == "get_request" || *name == "send_request" {
                    props["request_id"] = json!({"type": "string"});
                }
                ToolDef {
                    name: (*name).to_owned(),
                    title: format!("T {name}"),
                    description: format!("D {name}"),
                    input_schema: json!({"type": "object", "properties": props,
                        "additionalProperties": false}),
                    output_schema: json!({"type": "object"}),
                    annotations: json!({"readOnlyHint": true}),
                }
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        self.seen.lock().unwrap().push(Seen {
            name: name.to_owned(),
            args,
            client: cx.client.clone(),
            origin: cx.origin.clone(),
        });
        self.log.lock().unwrap().push(format!("start {name}"));
        let act = (self.script.lock().unwrap().get_mut(name)).and_then(VecDeque::pop_front);
        let act = act.unwrap_or_else(|| match default_result(name) {
            Some(v) => Act::Ok(v),
            None => Act::Fail(CallError::UnknownTool(name.to_owned())),
        });
        let name = name.to_owned();
        Box::pin(async move {
            tokio::task::yield_now().await;
            self.log.lock().unwrap().push(format!("end {name}"));
            match act {
                Act::Ok(structured) => Ok(ToolResult {
                    structured,
                    is_error: false,
                }),
                Act::IsError(structured) => Ok(ToolResult {
                    structured,
                    is_error: true,
                }),
                Act::Fail(e) => Err(e),
            }
        })
    }
}

/// E with service A over tools T, F answering `replies`.
async fn rig(provider: AiProvider, replies: Vec<FakeReply>) -> (Fx, Arc<ScriptTools>) {
    let mut fx = fx(provider, replies).await;
    let t = Arc::new(ScriptTools::default());
    fx.m.ai = AiService::new(AiLimits::default()).with_tools(t.clone());
    (fx, t)
}

fn tools(text: &str, calls: &[(&str, &str, &str)]) -> FakeReply {
    FakeReply::Tools {
        text: text.into(),
        calls: (calls.iter())
            .map(|(id, name, args)| ((*id).into(), (*name).into(), (*args).into()))
            .collect(),
    }
}

fn ws() -> String {
    json!({"workspace": W}).to_string()
}

fn ws_r1() -> String {
    json!({"workspace": W, "request_id": "r1"}).to_string()
}

/// Demo D.
fn demo() -> Vec<FakeReply> {
    vec![
        tools("Looking.", &[("c1", "list_collections", &ws())]),
        tools("", &[("c2", "get_request", &ws_r1())]),
        tools("", &[("c3", "send_request", &ws_r1())]),
        FakeReply::Text(vec!["Login returned ".into(), "200.".into()]),
    ]
}

/// One send: the preview sent, its events, `F.requests().len()` right after.
struct Round {
    sent: AiPreview,
    events: Vec<AiEvent>,
    requests: usize,
}

/// Sends `p` from `"main"`, then Continues while a round ends `AwaitingContinue`.
async fn drive(fx: &Fx, p: AiPreview) -> Vec<Round> {
    let mut rounds = Vec::new();
    let mut p = Some(p);
    while let Some(sent) = p.take() {
        let (_, events) = send(&fx.m.ai, &fx.m.engine, &sent.preview_id, Some("main")).await;
        if let Some(AiEvent::AwaitingContinue { next }) = events.last() {
            p = Some(next.clone());
        }
        let requests = fx.f.requests().len();
        rounds.push(Round {
            sent,
            events,
            requests,
        });
        if rounds.len() >= 8 {
            break;
        }
    }
    rounds
}

/// Prepares Q (or `question`) and drives it to its end.
async fn run(fx: &Fx, question: &str) -> Vec<Round> {
    let p = prepare(&fx.m.ai, &fx.m.engine, q(question)).await.unwrap();
    drive(fx, p).await
}

fn deltas(events: &[AiEvent]) -> String {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::Delta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// `(call_id, tool, args)` of every `ToolCall`.
fn calls(events: &[AiEvent]) -> Vec<(String, String, String)> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolCall {
                call_id,
                tool,
                args,
            } => Some((call_id.clone(), tool.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// `detail` of every `ToolResult`.
fn details(events: &[AiEvent]) -> Vec<String> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolResult { detail, .. } => Some(detail.clone()),
            _ => None,
        })
        .collect()
}

fn next_of(events: &[AiEvent]) -> &AiPreview {
    match events.last() {
        Some(AiEvent::AwaitingContinue { next }) => next,
        other => panic!("not AwaitingContinue: {other:?}"),
    }
}

fn is_end(e: &AiEvent) -> bool {
    matches!(
        e,
        AiEvent::Done { .. }
            | AiEvent::Failed { .. }
            | AiEvent::Cancelled { .. }
            | AiEvent::AwaitingContinue { .. }
    )
}

/// `Delta*`, then each `ToolCall` followed by its `ToolResult`, then one end event.
fn assert_ordered(events: &[AiEvent]) {
    let ends = events.iter().filter(|e| is_end(e)).count();
    assert_eq!(ends, 1, "{events:?}");
    assert!(is_end(events.last().unwrap()), "{events:?}");
    let first_call = (events.iter()).position(|e| matches!(e, AiEvent::ToolCall { .. }));
    if let Some(at) = first_call {
        let late = events[at..].iter();
        assert!(
            !late.clone().any(|e| matches!(e, AiEvent::Delta { .. })),
            "{events:?}"
        );
    }
    for (i, e) in events.iter().enumerate() {
        if let AiEvent::ToolCall { call_id, .. } = e {
            match events.get(i + 1) {
                Some(AiEvent::ToolResult { call_id: r, .. }) => assert_eq!(r, call_id),
                other => panic!("ToolCall {call_id} then {other:?}"),
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_first_round_runs_c1_and_awaits_continue() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let p1 = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let (_, events) = send(&fx.m.ai, &fx.m.engine, &p1.preview_id, Some("main")).await;
    assert_eq!(deltas(&events), "Looking.");
    let rest: Vec<&AiEvent> = (events.iter())
        .filter(|e| !matches!(e, AiEvent::Delta { .. }))
        .collect();
    assert_eq!(rest.len(), 3, "{events:?}");
    assert!(
        matches!(rest[0], AiEvent::ToolCall { call_id, tool, .. } if call_id == "c1" && tool == "list_collections"),
        "{events:?}"
    );
    assert!(
        matches!(rest[1], AiEvent::ToolResult { call_id, outcome, .. }
            if call_id == "c1" && *outcome == sendrook_model::AiToolOutcome::Ok),
        "{events:?}"
    );
    let next = next_of(&events);
    assert_eq!(next.round, 2);
    assert_eq!(next.conversation_id, p1.conversation_id);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_c_each_send_makes_one_request_with_the_preview_bytes() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let p1 = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    assert_eq!(fx.f.requests().len(), 0);
    let rounds = drive(&fx, p1).await;
    assert_eq!(rounds.len(), 4);
    let requests = fx.f.requests();
    for (i, r) in rounds.iter().enumerate() {
        assert_eq!(r.requests, i + 1, "round {i}");
        assert_eq!(requests[i].body, r.sent.body_text.as_bytes(), "round {i}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_demo_ends_done_after_three_tools_in_order() {
    let (fx, t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(fx.f.requests().len(), 4);
    match rounds.last().and_then(|r| r.events.last()) {
        Some(AiEvent::Done { result }) => assert_eq!(result.text, "Login returned 200."),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        t.names(),
        ["list_collections", "get_request", "send_request"]
    );
}

fn messages(body: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(body).unwrap();
    (v["messages"].as_array().expect("messages").iter())
        .map(Value::to_string)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_each_preview_starts_with_the_previous_messages() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(rounds.len(), 4);
    for pair in rounds.windows(2).take(2) {
        let before = messages(&pair[0].sent.body_text);
        let after = messages(&pair[1].sent.body_text);
        assert!(after.len() > before.len());
        assert_eq!(after[..before.len()], before[..]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_appended_text_names_each_tool_result() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    let c1 = &details(&rounds[0].events)[0];
    let p2 = &rounds[1].sent.appended_text;
    assert!(p2.starts_with(&format!("list_collections: {c1}")), "{p2}");
    let p4 = &rounds[3].sent.appended_text;
    assert!(p4.contains("send_request: "), "{p4}");
    assert!(p4.contains("\"status\":200"), "{p4}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_tools_run_one_after_another() {
    let reply = tools(
        "",
        &[
            ("c1", "list_workspaces", "{}"),
            ("c2", "list_collections", &ws()),
            ("c3", "get_request", &ws_r1()),
        ],
    );
    let (fx, t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    assert!(matches!(
        rounds[0].events.last(),
        Some(AiEvent::AwaitingContinue { .. })
    ));
    let log = t.log.lock().unwrap().clone();
    let want = [
        "start list_workspaces",
        "end list_workspaces",
        "start list_collections",
        "end list_collections",
        "start get_request",
        "end get_request",
    ];
    assert_eq!(log, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_calls_carry_the_assistant_client_and_the_window() {
    let one = || vec![tools("", &[("c1", "list_workspaces", "{}")])];
    let (fx, t) = rig(AiProvider::Anthropic, one()).await;
    run(&fx, QUESTION).await;
    let seen = t.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].client, "Sendrook Assistant");
    assert_eq!(seen[0].origin.as_deref(), Some("main"));

    let (fx, t) = rig(AiProvider::Anthropic, one()).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = ai.ai_prepare(e, q(QUESTION)).await.unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let cancel = sendrook_engine::CancellationToken::new();
    let drain = async { while rx.recv().await.is_some() {} };
    let (sent, ()) = tokio::join!(ai.ai_send(e, &p.preview_id, tx, cancel), drain);
    sent.unwrap();
    let seen = t.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].client, "Sendrook Assistant");
    assert_eq!(seen[0].origin, None);
}
