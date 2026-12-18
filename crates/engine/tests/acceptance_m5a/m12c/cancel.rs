//! Cancelling an agent round: mid-reply keeps nothing of the round, during a tool call
//! fires the tool's cancel, skips the calls after it and reports every call cancelled;
//! one `Cancelled` ending each time.

use sendrook_model::{AiEvent, AiProvider, AiToolOutcome};
use sendrook_test_support::ai::Stall;
use serde_json::json;

use super::support::{
    Fx, MAIN, QUESTION, Step, cancelled, conv, demo, done, ending, fx, fx_with, json, must, q_in,
    req_args, results, scripted, text, tool_result_blocks, tools,
};
use sendrook_ai::AiLimits;

/// First delta of the reply cancelled mid-stream.
const PARTIAL: &str = "Partial-zq1 ";

/// F stalls after the first delta of its first reply.
async fn mid_stream() -> Fx {
    fx_with(AiProvider::Anthropic, AiLimits::default(), |_| {
        let mut s = scripted(AiProvider::Anthropic, vec![text(&[PARTIAL, "rest"])]);
        s.stall = Stall::MidStream(3000);
        s
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_cancel_mid_reply_keeps_nothing_of_the_round() {
    let fx = mid_stream().await;
    let p1 = fx.ask().await;
    let (r, events) = fx.send_cancel_on_delta(&p1).await;
    must(r);
    assert_eq!(cancelled(&events), PARTIAL);
    let next = must(fx.prepare(q_in(&conv(&p1), "another question")).await);
    assert!(!next.body_text.contains(QUESTION), "{}", next.body_text);
    assert!(
        !next.body_text.contains(PARTIAL.trim()),
        "{}",
        next.body_text
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_cancel_during_a_send_fires_the_tool_cancel() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    fx.t.script("send_request", Step::WaitCancel);
    let p1 = fx.ask().await;
    let rounds = fx.drive_up_to(p1, 2).await;
    assert_eq!(rounds.len(), 2);
    let p3 = match ending(&rounds[1].events) {
        AiEvent::AwaitingContinue { next } => next.clone(),
        other => panic!("{other:?}"),
    };
    let (r, events) = fx.send_cancel_on_wait(&p3).await;
    must(r);
    assert_eq!(fx.t.cancels(), 1);
    let res = results(&events);
    assert_eq!(res.len(), 1, "{events:?}");
    assert_eq!(res[0].call_id, "c3");
    assert_eq!(res[0].outcome, AiToolOutcome::Cancelled);
    assert_eq!(res[0].code.as_deref(), Some("cancelled"));
    assert_eq!(cancelled(&events), "");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AiEvent::AwaitingContinue { .. })),
        "{events:?}"
    );
}

/// F asks `send_request` twice (c5, c6), then answers text; T waits on the first.
async fn two_sends() -> (Fx, String, Vec<AiEvent>) {
    let fx = fx(AiProvider::Anthropic, |w| {
        let a = req_args(w, "r1");
        vec![
            tools(
                "",
                &[("c5", "send_request", &a), ("c6", "send_request", &a)],
            ),
            text(&["ok"]),
        ]
    })
    .await;
    fx.t.script("send_request", Step::WaitCancel);
    let p1 = fx.ask().await;
    let id = conv(&p1);
    let (r, events) = fx.send_cancel_on_wait(&p1).await;
    must(r);
    (fx, id, events)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_cancel_skips_later_calls_and_reports_all_cancelled() {
    let (fx, id, events) = two_sends().await;
    assert_eq!(fx.t.names(), ["send_request"]);
    let shape: Vec<String> = (events.iter())
        .filter(|e| !matches!(e, AiEvent::Delta { .. }))
        .map(|e| match e {
            AiEvent::ToolCall { call_id, .. } => format!("call {call_id}"),
            AiEvent::ToolResult {
                call_id, outcome, ..
            } => format!("result {call_id} {outcome:?}"),
            AiEvent::Cancelled { text } => format!("cancelled {text:?}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        shape,
        [
            "call c5",
            "result c5 Cancelled",
            "call c6",
            "result c6 Cancelled",
            "cancelled \"\"",
        ]
    );

    let p = must(fx.prepare(q_in(&id, "and now?")).await);
    let (r, next) = fx.try_send(&p, Some(MAIN)).await;
    must(r);
    done(&next);
    let body = json(&p.body_text);
    for call in ["c5", "c6"] {
        let blocks = tool_result_blocks(&body, call);
        assert_eq!(blocks.len(), 1, "{call}: {blocks:?}");
        assert_eq!(
            json(blocks[0]["content"].as_str().unwrap()),
            json!({"code": "cancelled"})
        );
        assert_eq!(blocks[0]["is_error"], true, "{call}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_a_cancelled_round_ends_once_cancelled() {
    let fx = mid_stream().await;
    let p1 = fx.ask().await;
    let (_, mid) = fx.send_cancel_on_delta(&p1).await;
    let (_, _, tool) = two_sends().await;
    for events in [mid, tool] {
        assert!(
            matches!(ending(&events), AiEvent::Cancelled { .. }),
            "{events:?}"
        );
        assert!(
            !events.iter().any(|e| matches!(e, AiEvent::Failed { .. })),
            "{events:?}"
        );
    }
}
