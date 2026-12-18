//! Caps of one reply: calls, args and result sizes, and the size of the next
//! preview.

use sendrook_ai::AiLimits;
use sendrook_model::{AiEvent, AiProvider, AiToolOutcome};
use serde_json::{Value, json};

use super::{
    Act, QUESTION, awaiting, code, failed, no_tool_events, one, prepare, q, result_blocks, rig,
    script, tools, with_id,
};

/// `{"workspace":"aaa…"}` of exactly `len` bytes.
fn args_of_len(len: usize) -> String {
    format!(r#"{{"workspace":"{}"}}"#, "a".repeat(len - 16))
}

fn big() -> Value {
    json!({"text": "a".repeat(40_000)})
}

/// The content of `big()` as sent: the first 32 768 bytes and the cut mark.
fn big_cut() -> String {
    let full = big().to_string();
    format!("{}\n[truncated]", &full[..32_768])
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_a_fifth_call_gets_the_calls_limit_result() {
    let calls: Vec<(String, &str, &str)> = (1..=5)
        .map(|i| (format!("c{i}"), "list_workspaces", "{}"))
        .collect();
    let calls: Vec<(&str, &str, &str)> = (calls.iter())
        .map(|(i, n, a)| (i.as_str(), *n, *a))
        .collect();
    let s = script(AiProvider::Anthropic, vec![tools(&calls)]);
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let events = one(&fx, &t, &p).await;
    assert_eq!(t.calls(), 4);
    let results: Vec<_> = (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolResult {
                outcome,
                code,
                detail,
                ..
            } => Some((*outcome, code.clone(), detail.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 5, "{events:?}");
    assert_eq!(results[4].0, AiToolOutcome::Error);
    assert_eq!(results[4].1.as_deref(), Some("ai.tool_calls_limit"));
    assert_eq!(results[4].2, "{\"code\":\"ai.tool_calls_limit\",\"max\":4}");
    assert_eq!(result_blocks(&awaiting(&events).body_text).len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_args_over_the_limit_drop_the_round() {
    let args = args_of_len(65_537);
    let s = script(
        AiProvider::Anthropic,
        vec![tools(&[("c1", "list_workspaces", &args)])],
    );
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p1 = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p1.conversation_id.clone().unwrap();
    let events = one(&fx, &t, &p1).await;
    assert!(no_tool_events(&events), "{events:?}");
    let (c, detail) = failed(&events);
    assert_eq!(c, "ai.tool_args_too_long");
    assert_eq!(detail.get("limit").map(String::as_str), Some("65536"));
    assert_eq!(t.calls(), 0);
    let next = ai.ai_continue(e, Some("main"), &id).await;
    assert_eq!(code(next), "ai.conversation_missing");
    let again = prepare(ai, e, with_id(QUESTION, &id)).await.unwrap();
    assert_eq!(again.body_text, p1.body_text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_args_at_the_limit_run() {
    let args = args_of_len(65_536);
    assert!(serde_json::from_str::<Value>(&args).is_ok());
    let s = script(
        AiProvider::Anthropic,
        vec![tools(&[("c1", "list_workspaces", &args)])],
    );
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    awaiting(&one(&fx, &t, &p).await);
    assert_eq!(t.calls(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_a_long_result_is_cut_with_a_mark() {
    let s = script(
        AiProvider::Anthropic,
        vec![tools(&[("c1", "get_request", "{}")])],
    );
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    t.then("get_request", Act::Ok(big()));
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let events = one(&fx, &t, &p).await;
    let detail = (events.iter()).find_map(|e| match e {
        AiEvent::ToolResult { detail, .. } => Some(detail.clone()),
        _ => None,
    });
    assert_eq!(detail.as_deref(), Some(big_cut().as_str()));
    let blocks = result_blocks(&awaiting(&events).body_text);
    assert_eq!(blocks[0]["content"], Value::String(big_cut()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_a_secret_across_the_cut_is_masked_before_it() {
    let header = "eyJhbGciOiJIUzI1NiJ9";
    let jwt = format!("{header}.eyJ{}.c2lnbmF0dXJlc2ln", "x".repeat(80));
    // `{"text":"` is 9 bytes: the JWT starts at byte 32 700, the cut falls in its payload.
    let text = format!("{} {jwt}", "a".repeat(32_690));
    let s = script(
        AiProvider::Anthropic,
        vec![tools(&[("c1", "get_request", "{}")])],
    );
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    t.then("get_request", Act::Ok(json!({ "text": text })));
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let events = one(&fx, &t, &p).await;
    let detail = (events.iter())
        .find_map(|e| match e {
            AiEvent::ToolResult { detail, .. } => Some(detail.clone()),
            _ => None,
        })
        .expect("result detail");
    assert!(!detail.contains(header), "{}", &detail[32_600..]);
    assert!(detail.contains("***"));
    assert!(!awaiting(&events).body_text.contains(header));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_the_round_whose_next_preview_is_too_long_fails() {
    let reply = || {
        tools(&[
            ("a", "get_request", "{}"),
            ("b", "get_request", "{}"),
            ("c", "get_request", "{}"),
            ("d", "get_request", "{}"),
        ])
    };
    let s = script(AiProvider::Anthropic, (0..5).map(|_| reply()).collect());
    let (fx, t) = rig(AiProvider::Anthropic, AiLimits::default(), s).await;
    for _ in 0..20 {
        t.then("get_request", Act::Ok(big()));
    }
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p1 = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p1.conversation_id.clone().unwrap();
    let mut p = p1;
    for _ in 1..=3 {
        p = awaiting(&one(&fx, &t, &p).await);
    }
    let (c, detail) = failed(&one(&fx, &t, &p).await);
    assert_eq!(c, "ai.conversation_too_long");
    assert_eq!(detail.get("limit").map(String::as_str), Some("524288"));
    assert_eq!(fx.f.requests().len(), 4);
    let next = ai.ai_continue(e, Some("main"), &id).await;
    assert_eq!(code(next), "ai.conversation_too_long");
}
