//! Tool results as events: order, outcome mapping, the detail as sent, synthetic
//! results of failed calls.

use sendrook_model::{AiArtifactKind, AiEvent, AiProvider, AiSegment, AiToolOutcome};
use sendrook_test_support::ai::FakeReply;
use serde_json::{Value, json};

use super::{Act, QUESTION, assert_ordered, demo, details, next_of, rig, run, tools, ws, ws_r1};

/// `(call_id, outcome, code, status, detail)` of every `ToolResult`.
type Res = (String, AiToolOutcome, Option<String>, Option<u16>, String);

fn results(events: &[AiEvent]) -> Vec<Res> {
    (events.iter())
        .filter_map(|e| match e {
            AiEvent::ToolResult {
                call_id,
                outcome,
                code,
                status,
                detail,
                ..
            } => Some((
                call_id.clone(),
                *outcome,
                code.clone(),
                *status,
                detail.clone(),
            )),
            _ => None,
        })
        .collect()
}

/// Tool result contents of the last `n` results in `body`.
fn sent_contents(provider: AiProvider, body: &str, n: usize) -> Vec<String> {
    let v: Value = serde_json::from_str(body).unwrap();
    let messages = v["messages"].as_array().unwrap();
    let all: Vec<String> = match provider {
        AiProvider::Anthropic | AiProvider::Gateway => (messages.last().unwrap()["content"]
            .as_array()
            .unwrap()
            .iter())
        .filter(|b| b["type"] == "tool_result")
        .map(|b| b["content"].as_str().unwrap().to_owned())
        .collect(),
        _ => (messages.iter())
            .filter(|m| m["role"] == "tool")
            .map(|m| m["content"].as_str().unwrap().to_owned())
            .collect(),
    };
    all[all.len() - n..].to_vec()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_every_round_is_deltas_then_call_result_pairs_then_one_end() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(rounds.len(), 4);
    for r in &rounds {
        assert_ordered(&r.events);
    }
    let reply = tools(
        "Two.",
        &[
            ("c1", "list_workspaces", "{}"),
            ("c2", "list_collections", &ws()),
        ],
    );
    let (fx, _t) = rig(AiProvider::OpenAi, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    assert_ordered(&rounds[0].events);
    assert_eq!(results(&rounds[0].events).len(), 2);
}

fn three_sends() -> FakeReply {
    tools(
        "",
        &[
            ("c1", "send_request", &ws_r1()),
            ("c2", "send_request", &ws_r1()),
            ("c3", "send_request", &ws_r1()),
        ],
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_e_refusals_map_to_outcomes_and_await_continue() {
    let (fx, t) = rig(AiProvider::Anthropic, vec![three_sends()]).await;
    t.then(
        "send_request",
        Act::IsError(json!({"code": "mcp_server.permission_denied",
        "args": {"request": "Login"}, "message": "denied"})),
    );
    t.then(
        "send_request",
        Act::IsError(json!({"code": "mcp_server.permission_timeout",
        "args": {"request": "Login", "seconds": "45"}, "message": "t"})),
    );
    t.then(
        "send_request",
        Act::IsError(json!({"code": "mcp_server.busy", "args": {},
        "message": "b"})),
    );
    let rounds = run(&fx, QUESTION).await;
    let events = &rounds[0].events;
    let r = results(events);
    assert_eq!(r.len(), 3);
    assert_eq!(r[0].1, AiToolOutcome::Denied);
    assert_eq!(r[0].2.as_deref(), Some("mcp_server.permission_denied"));
    assert_eq!(r[0].3, None);
    assert_eq!(r[1].1, AiToolOutcome::Timeout);
    assert_eq!(r[2].1, AiToolOutcome::Error);
    assert_eq!(r[2].2.as_deref(), Some("mcp_server.busy"));
    assert!(matches!(
        events.last(),
        Some(AiEvent::AwaitingContinue { .. })
    ));
    assert!(!events.iter().any(|e| matches!(e, AiEvent::Failed { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_send_ok_carries_its_status_others_none() {
    let reply = tools(
        "",
        &[
            ("c1", "list_collections", &ws()),
            ("c2", "send_request", &ws_r1()),
        ],
    );
    let (fx, _t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    let r = results(&rounds[0].events);
    assert_eq!((r[0].1, r[0].3), (AiToolOutcome::Ok, None));
    assert_eq!((r[1].1, r[1].3), (AiToolOutcome::Ok, Some(200)));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_detail_is_the_content_sent_next() {
    for provider in [
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let (fx, _t) = rig(provider, demo()).await;
        let rounds = run(&fx, QUESTION).await;
        for r in &rounds[..3] {
            let d = details(&r.events);
            let next = next_of(&r.events);
            assert_eq!(
                d,
                sent_contents(provider, &next.body_text, d.len()),
                "{provider:?}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_reply_without_calls_is_done_with_its_artifact() {
    let curl = "curl -X POST -H 'Accept: application/json' https://api.example.com/login";
    let text = format!("Here:\n```sendrook-request\n{curl}\n```\n");
    let (fx, _t) = rig(AiProvider::Anthropic, vec![FakeReply::Text(vec![text])]).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(rounds.len(), 1);
    match rounds[0].events.last() {
        Some(AiEvent::Done { result }) => {
            let arts: Vec<_> = (result.segments.iter())
                .filter_map(|s| match s {
                    AiSegment::Artifact(a) => Some(a.kind),
                    _ => None,
                })
                .collect();
            assert_eq!(arts, [AiArtifactKind::Request]);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_a_unknown_tool_gets_a_synthetic_error() {
    let reply = tools("", &[("c1", "drop_db", "{}")]);
    let (fx, _t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    let events = &rounds[0].events;
    let r = results(events);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1, AiToolOutcome::Error);
    assert_eq!(r[0].2.as_deref(), Some("unknown_tool"));
    assert_eq!(r[0].4, "{\"code\":\"unknown_tool\",\"tool\":\"drop_db\"}");
    assert!(matches!(
        events.last(),
        Some(AiEvent::AwaitingContinue { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_b_broken_args_reach_the_tool_as_a_string() {
    let raw = "{\"workspace\":";
    for (provider, want) in [
        (AiProvider::Anthropic, r#""input":{}"#),
        (AiProvider::OpenAi, r#""arguments":"{\"workspace\":""#),
    ] {
        let reply = tools("", &[("c1", "list_collections", raw)]);
        let (fx, t) = rig(provider, vec![reply]).await;
        let rounds = run(&fx, QUESTION).await;
        assert_eq!(t.seen()[0].args, Value::String(raw.into()), "{provider:?}");
        let next = next_of(&rounds[0].events);
        assert!(
            next.body_text.contains(want),
            "{provider:?}: {}",
            next.body_text
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_c_invalid_params_gets_a_synthetic_error() {
    let reply = tools("", &[("c1", "get_request", &ws_r1())]);
    let (fx, t) = rig(AiProvider::Anthropic, vec![reply]).await;
    t.then(
        "get_request",
        Act::Fail(sendrook_mcp::server::CallError::InvalidParams("bad".into())),
    );
    let rounds = run(&fx, QUESTION).await;
    let r = results(&rounds[0].events);
    assert_eq!(r[0].1, AiToolOutcome::Error);
    assert_eq!(r[0].4, "{\"code\":\"invalid_params\",\"message\":\"bad\"}");
}
