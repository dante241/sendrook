//! Agent rounds: prepare starts a conversation without sending, each send is exactly
//! the previewed bytes, tool calls run in order between rounds, results are masked once
//! and kept byte for byte, event order, outcome mapping, the call context, and tool
//! failures reported back to the model.

use sendrook_ai::prompt;
use sendrook_mcp::server::CallError;
use sendrook_model::{AiArtifactKind, AiAsk, AiEvent, AiProvider, AiSegment, AiToolOutcome};
use sendrook_test_support::trace;
use serde_json::{Value, json};

use super::support::{
    CLIENT, JWT, MAIN, NAMES, NO_ID, QUESTION, SECRET, Step, awaiting, calls, code, conv, deltas,
    demo, done, ending, fx, is_end, json, q, q_in, raw_messages, req_args, results, text,
    tool_contents, tool_names, tools, ws_args,
};

/// `body` contains every message of `before`, byte for byte, at its start.
fn starts_with_messages(body: &str, before: &str) {
    let (now, then) = (raw_messages(body), raw_messages(before));
    assert!(now.len() > then.len(), "no message added");
    assert_eq!(now[..then.len()], then[..]);
}

// ---------------------------------------------------------------- prepare

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_prepare_starts_a_conversation_without_sending() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let p = fx.ask().await;
    let id = conv(&p);
    assert_eq!(id.len(), 32, "{id}");
    assert!(
        id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{id}"
    );
    assert_eq!(p.round, 1);
    assert_eq!(p.appended_text, prompt::user(&p.context_text, QUESTION));
    assert!(p.body_text.contains("\"tools\":["), "{}", p.body_text);
    assert_eq!(tool_names(&json(&p.body_text)), NAMES);
    assert_eq!(fx.f.requests().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_second_question_carries_the_first_exchange() {
    let fx = fx(AiProvider::Anthropic, |_| {
        vec![text(&["Login returned 200."])]
    })
    .await;
    let p1 = fx.ask().await;
    done(&fx.send(&p1).await);
    let second = "and the logout one?";
    let p2 = must_prepare(&fx, q_in(&conv(&p1), second)).await;
    assert_eq!(p2.round, 1);
    assert!(p2.appended_text.contains(second), "{}", p2.appended_text);
    assert!(!p2.appended_text.contains(QUESTION), "{}", p2.appended_text);
    super::support::in_order(&p2.body_text, &[QUESTION, "Login returned 200.", second]);
}

async fn must_prepare(fx: &super::support::Fx, ask: AiAsk) -> sendrook_model::AiPreview {
    super::support::must(fx.prepare(ask).await)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_unknown_conversation_and_blank_question_are_refused() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    assert_eq!(
        code(fx.prepare(q_in(NO_ID, QUESTION)).await),
        "ai.conversation_missing"
    );
    let blank = AiAsk {
        question: "  ".into(),
        ..q()
    };
    assert_eq!(code(fx.prepare(blank).await), "ai.question_empty");
    assert_eq!(fx.f.requests().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_two_prepares_share_a_body_and_only_the_first_sent_counts() {
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&["ok"])]).await;
    let p1 = fx.ask().await;
    let p2 = must_prepare(&fx, q_in(&conv(&p1), QUESTION)).await;
    assert_eq!(p1.body_text, p2.body_text);
    done(&fx.send(&p1).await);
    assert_eq!(fx.f.requests().len(), 1);
    let (r, events) = fx.try_send(&p2, Some(MAIN)).await;
    assert_eq!(code(r), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(fx.f.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_request_context_matches_the_plain_ask_and_is_masked() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let snapshot = fx.e.send_post_json().await;
    let agent = AiAsk {
        request_id: Some(fx.e.post_json),
        snapshot_id: Some(snapshot),
        include_body: true,
        ..q()
    };
    let plain = AiAsk {
        agent: false,
        ..agent.clone()
    };
    let p1 = must_prepare(&fx, agent).await;
    let m12a = must_prepare(&fx, plain).await;
    assert_eq!(p1.context_text, m12a.context_text);
    assert!(!p1.context_text.is_empty());
    assert!(!p1.context_text.contains(SECRET), "{}", p1.context_text);
    assert_eq!(p1.appended_text, prompt::user(&p1.context_text, QUESTION));
}

// ---------------------------------------------------------------- the demo

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_first_round_calls_a_tool_and_awaits_continue() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let p1 = fx.ask().await;
    let events = fx.send(&p1).await;
    assert_eq!(deltas(&events), ["Looking."]);
    let c = calls(&events);
    assert_eq!(c.len(), 1, "{events:?}");
    assert_eq!(
        (c[0].0.as_str(), c[0].1.as_str()),
        ("c1", "list_collections")
    );
    let r = results(&events);
    assert_eq!(r.len(), 1, "{events:?}");
    assert_eq!(r[0].call_id, "c1");
    assert_eq!(r[0].outcome, AiToolOutcome::Ok);
    let next = awaiting(&events);
    assert_eq!(next.round, 2);
    assert_eq!(next.conversation_id, p1.conversation_id);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_requests_only_follow_sends() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let p1 = fx.ask().await;
    assert_eq!(fx.f.requests().len(), 0);
    let rounds = fx.drive(p1).await;
    for (i, r) in rounds.iter().enumerate() {
        assert_eq!(r.requests, i + 1, "after send {}", i + 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_each_request_is_the_previewed_bytes() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    let got = fx.f.requests();
    assert_eq!(got.len(), 4);
    for (i, r) in rounds.iter().enumerate() {
        assert_eq!(got[i].body, r.preview.body_text.as_bytes(), "request {i}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_demo_runs_three_tools_and_ends_done() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    assert_eq!(fx.f.requests().len(), 4);
    assert_eq!(done(&rounds[3].events).text, "Login returned 200.");
    assert_eq!(
        fx.t.names(),
        ["list_collections", "get_request", "send_request"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_each_round_keeps_the_previous_messages_byte_for_byte() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    for i in 1..rounds.len() {
        starts_with_messages(
            &rounds[i].preview.body_text,
            &rounds[i - 1].preview.body_text,
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_appended_text_shows_the_tool_results() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    let c1 = &results(&rounds[0].events)[0];
    assert_eq!(
        rounds[1].preview.appended_text,
        format!("list_collections: {}", c1.detail)
    );
    let p4 = &rounds[3].preview.appended_text;
    assert!(p4.contains("send_request: "), "{p4}");
    assert!(p4.contains("\"status\":200"), "{p4}");
}

// ---------------------------------------------------------------- masking and logs

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_nothing_sent_or_shown_holds_the_jwt() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    for body in fx.bodies() {
        assert!(!body.contains(JWT), "a request holds the JWT");
    }
    for r in &rounds {
        assert!(!r.preview.body_text.contains(JWT));
        assert!(!r.preview.appended_text.contains(JWT));
        for res in results(&r.events) {
            assert!(!res.detail.contains(JWT), "{res:?}");
        }
    }
    for (i, id) in [(1, "c2"), (2, "c3")] {
        let res = &results(&rounds[i].events)[0];
        assert_eq!(res.call_id, id);
        assert!(res.detail.contains("***"), "{res:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_call_args_are_masked_in_events_but_reach_the_tools_whole() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![tools("", &[("c1", "get_request", &req_args(w, JWT))])]
    })
    .await;
    let p1 = fx.ask().await;
    let events = fx.send(&p1).await;
    let c = calls(&events);
    assert_eq!(c.len(), 1, "{events:?}");
    assert!(c[0].2.contains("***"), "{c:?}");
    assert!(!c[0].2.contains(JWT), "{c:?}");
    let seen = fx.t.seen();
    assert_eq!(seen[0].args["request_id"], JWT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_tool_results_are_resent_unchanged() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    let detail = &results(&rounds[0].events)[0].detail;
    let literal = serde_json::to_string(detail).unwrap();
    let bodies = fx.bodies();
    for (i, body) in bodies.iter().enumerate().skip(1) {
        assert!(body.contains(&literal), "body {i} lacks the c1 result");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_question_is_sent_verbatim() {
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&["ok"])]).await;
    let question = "token abc and key 123";
    let p = must_prepare(
        &fx,
        AiAsk {
            question: question.into(),
            ..q()
        },
    )
    .await;
    assert!(p.body_text.contains(question), "{}", p.body_text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_log_and_history_hold_nothing_of_the_agent() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    fx.e.send_post_json().await;
    let before = fx.e.traces().await;
    assert!(before.0 >= 1, "history is off: {before:?}");
    let mark = trace::mark();
    let rounds = fx.demo().await;
    let log = trace::since(mark);
    assert_eq!(rounds.len(), 4);
    for needle in [JWT, QUESTION, "Login returned"] {
        assert!(!log.contains(needle), "log holds {needle}");
    }
    for r in &rounds {
        assert!(!log.contains(&r.preview.body_text), "log holds a body_text");
        for res in results(&r.events) {
            assert!(!log.contains(&res.detail), "log holds a tool result");
        }
    }
    assert_eq!(fx.e.traces().await, before);
}

// ---------------------------------------------------------------- events and outcomes

/// Deltas before every call, each `ToolCall` right before its `ToolResult`, one end, last.
fn check_order(events: &[AiEvent]) {
    let first_call = events
        .iter()
        .position(|e| matches!(e, AiEvent::ToolCall { .. }));
    if let Some(at) = first_call {
        assert!(
            !events[at..]
                .iter()
                .any(|e| matches!(e, AiEvent::Delta { .. })),
            "a delta after a call: {events:?}"
        );
    }
    for (i, e) in events.iter().enumerate() {
        if let AiEvent::ToolCall { call_id, .. } = e {
            match events.get(i + 1) {
                Some(AiEvent::ToolResult { call_id: r, .. }) if r == call_id => {}
                other => panic!("{call_id} followed by {other:?}"),
            }
        }
    }
    ending(events);
    assert_eq!(events.iter().filter(|e| is_end(e)).count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_events_of_a_round_come_in_order() {
    let fx = fx(AiProvider::Anthropic, |w| {
        let mut d = demo(w);
        d[0] = tools(
            "Looking.",
            &[
                ("c1", "list_collections", &ws_args(w)),
                ("c1b", "list_workspaces", "{}"),
            ],
        );
        d
    })
    .await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    for r in &rounds {
        check_order(&r.events);
    }
}

/// F asks `send_request` once per round for three rounds, then answers text; T answers
/// denied, timeout and busy.
async fn refused() -> (super::support::Fx, Vec<super::support::Round>) {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![
            tools("", &[("c1", "send_request", &req_args(w, "r1"))]),
            tools("", &[("c2", "send_request", &req_args(w, "r1"))]),
            tools("", &[("c3", "send_request", &req_args(w, "r1"))]),
            text(&["done"]),
        ]
    })
    .await;
    for structured in [
        json!({"code": "mcp_server.permission_denied", "args": {"request": "Login"}, "message": "denied"}),
        json!({"code": "mcp_server.permission_timeout", "args": {"request": "Login", "seconds": "45"}, "message": "t"}),
        json!({"code": "mcp_server.busy", "args": {}, "message": "b"}),
    ] {
        fx.t.script("send_request", Step::IsError(structured));
    }
    let rounds = fx.demo().await;
    (fx, rounds)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_refusals_map_to_outcomes() {
    let (_fx, rounds) = refused().await;
    assert_eq!(rounds.len(), 4);
    let want = [
        (AiToolOutcome::Denied, "mcp_server.permission_denied"),
        (AiToolOutcome::Timeout, "mcp_server.permission_timeout"),
        (AiToolOutcome::Error, "mcp_server.busy"),
    ];
    for (r, (outcome, code)) in rounds.iter().zip(want) {
        let res = &results(&r.events)[0];
        assert_eq!(res.outcome, outcome, "{res:?}");
        assert_eq!(res.code.as_deref(), Some(code), "{res:?}");
        assert_eq!(res.status, None, "{res:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_send_ok_carries_the_status() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    let list = &results(&rounds[0].events)[0];
    assert_eq!((list.outcome, list.status), (AiToolOutcome::Ok, None));
    let send = &results(&rounds[2].events)[0];
    assert_eq!(send.tool, "send_request");
    assert_eq!((send.outcome, send.status), (AiToolOutcome::Ok, Some(200)));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_detail_is_the_content_sent_next() {
    for provider in [
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let fx = fx(provider, demo).await;
        let rounds = fx.demo().await;
        assert_eq!(rounds.len(), 4, "{provider:?}");
        for (i, round) in rounds.iter().take(3).enumerate() {
            let next = awaiting(&round.events);
            let sent = tool_contents(provider, &json(&next.body_text));
            let details: Vec<String> = results(&round.events)
                .into_iter()
                .map(|r| r.detail)
                .collect();
            assert_eq!(
                sent[sent.len() - details.len()..],
                details[..],
                "{provider:?} round {i}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_e_refused_rounds_still_await_continue() {
    let (_fx, rounds) = refused().await;
    assert_eq!(rounds.len(), 4);
    for r in &rounds[..3] {
        assert!(
            matches!(ending(&r.events), AiEvent::AwaitingContinue { .. }),
            "{:?}",
            r.events
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_reply_without_calls_ends_done_with_artifacts() {
    let fenced = "Try this:\n```sendrook-request\ncurl http://127.0.0.1:9/uuid\n```";
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&[fenced])]).await;
    let p = fx.ask().await;
    let result = done(&fx.send(&p).await);
    let kinds: Vec<AiArtifactKind> = (result.segments.iter())
        .filter_map(|s| match s {
            AiSegment::Artifact(a) => Some(a.kind),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, [AiArtifactKind::Request]);
}

// ---------------------------------------------------------------- call context

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_calls_run_one_after_another() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![tools(
            "",
            &[
                ("c1", "list_workspaces", "{}"),
                ("c2", "list_collections", &ws_args(w)),
                ("c3", "get_request", &req_args(w, "r1")),
            ],
        )]
    })
    .await;
    let p = fx.ask().await;
    awaiting(&fx.send(&p).await);
    assert_eq!(
        fx.t.order(),
        [
            "start list_workspaces",
            "end list_workspaces",
            "start list_collections",
            "end list_collections",
            "start get_request",
            "end get_request",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_calls_name_the_assistant_and_the_sending_window() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let rounds = fx.demo().await;
    assert_eq!(rounds.len(), 4);
    for s in fx.t.seen() {
        assert_eq!(s.client, CLIENT, "{s:?}");
        assert_eq!(s.origin.as_deref(), Some(MAIN), "{s:?}");
    }

    let fx = super::support::fx(AiProvider::Anthropic, demo).await;
    let p = super::support::must(fx.a.ai_prepare(fx.engine(), q()).await);
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let send =
        fx.a.ai_send(fx.engine(), &p.preview_id, tx, Default::default());
    let (r, events) = tokio::join!(send, super::support::drain(&mut rx));
    super::support::must(r);
    awaiting(&events);
    let seen = fx.t.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].client, CLIENT);
    assert_eq!(seen[0].origin, None);
}

// ---------------------------------------------------------------- tool failures

#[tokio::test(flavor = "multi_thread")]
async fn ac23_a_unknown_tool_is_reported_back() {
    let fx = fx(AiProvider::Anthropic, |_| {
        vec![tools("", &[("c1", "drop_db", "{}")])]
    })
    .await;
    fx.t.script(
        "drop_db",
        Step::Fail(CallError::UnknownTool("drop_db".into())),
    );
    let p = fx.ask().await;
    let events = fx.send(&p).await;
    let res = &results(&events)[0];
    assert_eq!(res.outcome, AiToolOutcome::Error);
    assert_eq!(res.code.as_deref(), Some("unknown_tool"));
    assert_eq!(res.detail, r#"{"code":"unknown_tool","tool":"drop_db"}"#);
    awaiting(&events);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_b_unparsable_args_are_passed_raw_and_rendered_per_format() {
    let raw = "{\"workspace\":";
    for provider in [AiProvider::Anthropic, AiProvider::OpenAi] {
        let fx = fx(provider, |_| {
            vec![tools("", &[("c1", "list_collections", raw)])]
        })
        .await;
        let p = fx.ask().await;
        let next = awaiting(&fx.send(&p).await);
        assert_eq!(
            fx.t.seen()[0].args,
            Value::String(raw.into()),
            "{provider:?}"
        );
        let body = json(&next.body_text);
        let assistant = (body["messages"].as_array().unwrap().iter())
            .find(|m| m["role"] == "assistant")
            .expect("no assistant message")
            .clone();
        match provider {
            AiProvider::Anthropic => {
                let block = (assistant["content"].as_array().unwrap().iter())
                    .find(|b| b["type"] == "tool_use")
                    .expect("no tool_use")
                    .clone();
                assert_eq!(block["input"], json!({}));
            }
            _ => assert_eq!(assistant["tool_calls"][0]["function"]["arguments"], raw),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_c_invalid_params_are_reported_back() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![tools("", &[("c1", "get_request", &req_args(w, "r1"))])]
    })
    .await;
    fx.t.script(
        "get_request",
        Step::Fail(CallError::InvalidParams("bad".into())),
    );
    let p = fx.ask().await;
    let events = fx.send(&p).await;
    let res = &results(&events)[0];
    assert_eq!(res.outcome, AiToolOutcome::Error);
    assert_eq!(res.detail, r#"{"code":"invalid_params","message":"bad"}"#);
}
