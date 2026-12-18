//! Cancel during a reply or during the tool phase, and the reply timeouts that
//! only count while a round reads its reply.

use std::sync::atomic::Ordering;

use sendrook_ai::AiLimits;
use sendrook_model::{AiEvent, AiProvider, AiToolOutcome};
use sendrook_test_support::ai::{FakeReply, FakeScript, Stall};
use serde_json::json;

use super::{
    Act, QUESTION, awaiting, failed, one, prepare, q, result_blocks, rig, script, send_until,
    tools, with_id,
};

/// Exactly one end event, `Cancelled {text}`, and no `Failed`.
fn assert_cancelled(events: &[AiEvent], text: &str) {
    let ends = (events.iter())
        .filter(|e| {
            matches!(
                e,
                AiEvent::Done { .. }
                    | AiEvent::Failed { .. }
                    | AiEvent::Cancelled { .. }
                    | AiEvent::AwaitingContinue { .. }
            )
        })
        .count();
    assert_eq!(ends, 1, "{events:?}");
    match events.last() {
        Some(AiEvent::Cancelled { text: got }) => assert_eq!(got, text),
        other => panic!("not Cancelled: {other:?}"),
    }
}

fn is_call(e: &AiEvent, id: &str) -> bool {
    matches!(e, AiEvent::ToolCall { call_id, .. } if call_id == id)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_d_cancel_mid_reply_keeps_nothing_of_the_round() {
    let asked = "cancelled question zq8";
    let s = FakeScript {
        deltas: vec!["Partial zq7 ".into(), "rest".into()],
        stall: Stall::MidStream(5_000),
        ..script(AiProvider::Anthropic, vec![])
    };
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(asked)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();
    let first_delta = |e: &AiEvent| matches!(e, AiEvent::Delta { .. });
    let (_, events) = send_until(&fx, &t, &p, first_delta, false).await;
    assert_cancelled(&events, "Partial zq7 ");
    let next = prepare(ai, e, with_id("next one", &id)).await.unwrap();
    assert!(!next.body_text.contains(asked), "{}", next.body_text);
    assert!(
        !next.body_text.contains("Partial zq7"),
        "{}",
        next.body_text
    );
}

/// Demo D: c1 `list_collections`, c2 `get_request`, c3 `send_request`, then a text.
fn demo() -> Vec<FakeReply> {
    let ws = json!({"workspace": "/w"}).to_string();
    let r1 = json!({"workspace": "/w", "request_id": "r1"}).to_string();
    vec![
        tools(&[("c1", "list_collections", &ws)]),
        tools(&[("c2", "get_request", &r1)]),
        tools(&[("c3", "send_request", &r1)]),
        FakeReply::Text(vec!["Login returned 200.".into()]),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_d_cancel_while_a_tool_waits_cancels_it() {
    let s = script(AiProvider::Anthropic, demo());
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    t.then("send_request", Act::WaitCancel);
    let mut p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    for _ in 0..2 {
        p = awaiting(&one(&fx, &t, &p).await);
    }
    let (_, events) = send_until(&fx, &t, &p, |e| is_call(e, "c3"), true).await;
    assert!(t.cancel_seen.load(Ordering::SeqCst));
    let result = (events.iter()).find_map(|e| match e {
        AiEvent::ToolResult {
            call_id,
            outcome,
            code,
            ..
        } if call_id == "c3" => Some((*outcome, code.clone())),
        _ => None,
    });
    assert_eq!(
        result,
        Some((AiToolOutcome::Cancelled, Some("cancelled".into())))
    );
    assert_cancelled(&events, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_d_calls_after_the_cancelled_one_never_run() {
    let r1 = json!({"workspace": "/w", "request_id": "r1"}).to_string();
    let replies = vec![
        tools(&[("c5", "send_request", &r1), ("c6", "send_request", &r1)]),
        FakeReply::Text(vec!["ok".into()]),
    ];
    let s = script(AiProvider::Anthropic, replies);
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    t.then("send_request", Act::WaitCancel);
    t.then("send_request", Act::WaitCancel);
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();
    let (_, events) = send_until(&fx, &t, &p, |e| is_call(e, "c5"), true).await;
    assert_eq!(t.names(), ["send_request"]);
    let shape: Vec<String> = (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolCall { call_id, .. } => Some(format!("call {call_id}")),
            AiEvent::ToolResult {
                call_id, outcome, ..
            } => Some(format!("result {call_id} {outcome:?}")),
            AiEvent::Cancelled { text } => Some(format!("cancelled {text:?}")),
            AiEvent::Delta { .. } => None,
            other => Some(format!("{other:?}")),
        })
        .collect();
    let want = [
        "call c5",
        "result c5 Cancelled",
        "call c6",
        "result c6 Cancelled",
        "cancelled \"\"",
    ];
    assert_eq!(shape, want);
    assert_cancelled(&events, "");

    let next = prepare(ai, e, with_id("next one", &id)).await.unwrap();
    let blocks = result_blocks(&next.body_text);
    let cancelled = r#"{"code":"cancelled"}"#;
    for id in ["c5", "c6"] {
        let b = (blocks.iter()).find(|b| b["tool_use_id"] == id);
        let b = b.unwrap_or_else(|| panic!("no result {id}: {}", next.body_text));
        assert_eq!(b["content"], cancelled);
        assert_eq!(b["is_error"], true);
    }
    let events = one(&fx, &t, &next).await;
    let shown = format!("{events:?}");
    assert!(!shown.contains("invalid tool history"), "{shown}");
    assert!(
        !events.iter().any(|e| matches!(e, AiEvent::Failed { .. })),
        "{shown}"
    );
}

fn total(ms: u64) -> AiLimits {
    AiLimits {
        total_ms: ms,
        ..AiLimits::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_a_slow_tool_is_outside_the_reply_timeout() {
    let r1 = json!({"workspace": "/w", "request_id": "r1"}).to_string();
    let s = script(
        AiProvider::Anthropic,
        vec![tools(&[("c1", "send_request", &r1)])],
    );
    let (fx, t) = rig(AiProvider::Anthropic, total(400), s).await;
    t.then("send_request", Act::Sleep(800, json!({"status": 200})));
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    awaiting(&one(&fx, &t, &p).await);
}

fn timed_out(events: &[AiEvent]) -> bool {
    (events.iter()).any(|e| matches!(e, AiEvent::Failed { error } if error.code == "ai.timeout"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_the_total_timeout_restarts_each_round() {
    let replies = vec![
        tools(&[("c1", "list_workspaces", "{}")]),
        FakeReply::Text(vec!["fine".into()]),
    ];
    let s = FakeScript {
        stall: Stall::BeforeHead(600),
        ..script(AiProvider::Anthropic, replies)
    };
    let (fx, t) = rig(AiProvider::Anthropic, total(1_000), s).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let first = one(&fx, &t, &p).await;
    assert!(!timed_out(&first), "{first:?}");
    let second = one(&fx, &t, &awaiting(&first)).await;
    assert!(!timed_out(&second), "{second:?}");
    assert!(
        matches!(second.last(), Some(AiEvent::Done { .. })),
        "{second:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_a_reply_over_the_total_times_out() {
    let s = FakeScript {
        deltas: (1..=5).map(|i| format!("d{i} ")).collect(),
        stall: Stall::Drip(150),
        ..script(AiProvider::Anthropic, vec![])
    };
    let (fx, t) = rig(AiProvider::Anthropic, total(400), s).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let (c, detail) = failed(&one(&fx, &t, &p).await);
    assert_eq!(c, "ai.timeout");
    assert_eq!(detail.get("phase").map(String::as_str), Some("total"));
}
