//! Agent conversations through the engine: prepare, send, previews bound to their
//! conversation, engine and window.

use sendrook_ai::prompt;
use sendrook_model::{AiEvent, AiProvider};
use sendrook_test_support::ai::FakeReply;
use serde_json::Value;

use super::support::{QUESTION, TOOL_NAMES, code, fx, prepare, q, second_engine, send};

fn done_reply() -> FakeReply {
    FakeReply::Text(vec!["Login returned 200.".into()])
}

fn ends_done(events: &[AiEvent]) -> bool {
    matches!(events.last(), Some(AiEvent::Done { .. }))
}

fn tool_reply(id: &str) -> FakeReply {
    FakeReply::Tools {
        text: String::new(),
        calls: vec![(id.into(), "list_workspaces".into(), "{}".into())],
    }
}

fn next_of(events: &[AiEvent]) -> sendrook_model::AiPreview {
    match events.last() {
        Some(AiEvent::AwaitingContinue { next }) => next.clone(),
        other => panic!("not AwaitingContinue: {other:?}"),
    }
}

fn with_id(question: &str, id: &str) -> sendrook_model::AiAsk {
    sendrook_model::AiAsk {
        conversation_id: Some(id.to_owned()),
        ..q(question)
    }
}

#[tokio::test]
async fn ac10_a_agent_prepare_sends_nothing_and_offers_the_tools() {
    let fx = fx(AiProvider::Anthropic, vec![]).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.as_deref().expect("conversation id");
    assert_eq!(id.len(), 32, "{id}");
    assert!(
        id.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{id}"
    );
    assert_eq!(p.round, 1);
    assert_eq!(p.appended_text, prompt::user(&p.context_text, QUESTION));
    assert!(p.body_text.contains("\"tools\":["), "{}", p.body_text);
    let at: Vec<usize> = (TOOL_NAMES.iter())
        .map(|name| p.body_text.find(&format!("\"{name}\"")).expect(name))
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
    assert_eq!(fx.f.requests().len(), 0);
}

#[tokio::test]
async fn ac09_d_agent_system_names_the_open_workspace() {
    let fx = fx(AiProvider::Anthropic, vec![]).await;
    let p = prepare(&fx.m.ai, &fx.m.engine, q(QUESTION)).await.unwrap();
    let body: Value = serde_json::from_str(&p.body_text).unwrap();
    assert_eq!(
        body["system"],
        Value::String(prompt::agent_system("en", Some(&fx.root)))
    );
}

#[tokio::test]
async fn ac10_b_second_question_carries_the_first_exchange() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p1 = prepare(ai, e, q(QUESTION)).await.unwrap();
    let (sent, events) = send(ai, e, &p1.preview_id, Some("main")).await;
    sent.unwrap();
    assert!(ends_done(&events), "{events:?}");

    let id = p1.conversation_id.unwrap();
    let q2 = "and the logout one?";
    let p2 = prepare(ai, e, with_id(q2, &id)).await.unwrap();
    assert_eq!(p2.round, 1);
    assert!(p2.appended_text.contains(q2), "{}", p2.appended_text);
    assert!(!p2.appended_text.contains(QUESTION), "{}", p2.appended_text);
    let body = &p2.body_text;
    let first = body.find(QUESTION).expect("question 1");
    let reply = body.find("Login returned 200.").expect("reply 1");
    let second = body.find(q2).expect("question 2");
    assert!(first < reply && reply < second, "{body}");
}

#[tokio::test]
async fn ac10_d_two_prepares_share_a_body_and_only_one_is_sent() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let x = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = x.conversation_id.clone().unwrap();
    let p1 = prepare(ai, e, with_id(QUESTION, &id)).await.unwrap();
    let p2 = prepare(ai, e, with_id(QUESTION, &id)).await.unwrap();
    assert_eq!(p1.body_text, p2.body_text);

    let (sent, events) = send(ai, e, &p1.preview_id, Some("main")).await;
    sent.unwrap();
    assert!(ends_done(&events), "{events:?}");
    let (sent, _) = send(ai, e, &p2.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert_eq!(fx.f.requests().len(), 1);
}

#[tokio::test]
async fn ac10_e_agent_context_equals_the_one_shot_context() {
    let fx = fx(AiProvider::Anthropic, vec![]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let view = fx.m.send(fx.shop.post_json).await;
    let agent = sendrook_model::AiAsk {
        request_id: Some(fx.shop.post_json),
        snapshot_id: Some(view.snapshot_id),
        include_body: true,
        ..q(QUESTION)
    };
    let one_shot = sendrook_model::AiAsk {
        agent: false,
        ..agent.clone()
    };
    let p1 = prepare(ai, e, agent).await.unwrap();
    let m12a = prepare(ai, e, one_shot).await.unwrap();
    assert_eq!(p1.context_text, m12a.context_text);
    assert!(!p1.context_text.contains("s3cret"), "{}", p1.context_text);
    assert_eq!(p1.appended_text, prompt::user(&p1.context_text, QUESTION));
}

#[tokio::test]
async fn ac18_a_b_too_long_question_sends_and_keeps_nothing() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let (sent, _) = send(ai, e, &p.preview_id, Some("main")).await;
    sent.unwrap();
    let id = p.conversation_id.unwrap();

    let long = "a".repeat(600_000);
    for ask in [with_id(&long, &id), q(&long)] {
        let err = prepare(ai, e, ask).await.expect_err("too long");
        assert_eq!(err.code(), "ai.conversation_too_long");
        assert_eq!(err.args().get("limit").map(String::as_str), Some("524288"));
    }
    assert_eq!(fx.f.requests().len(), 1);

    // The failed new question made no conversation: 3 more still keep this one.
    for _ in 0..3 {
        prepare(ai, e, q(QUESTION)).await.unwrap();
    }
    let short = prepare(ai, e, with_id("short one", &id)).await.unwrap();
    assert!(!short.body_text.contains(&long[..1000]));
}

#[tokio::test]
async fn ac21_a_preview_of_an_older_revision_expires() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let other = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = other.conversation_id.clone().unwrap();
    let p = prepare(ai, e, with_id(QUESTION, &id)).await.unwrap();
    let (sent, _) = send(ai, e, &other.preview_id, Some("main")).await;
    sent.unwrap();
    let (sent, events) = send(ai, e, &p.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(fx.f.requests().len(), 1);
}

#[tokio::test]
async fn ac21_a_a_tool_round_expires_the_other_preview_of_its_revision() {
    let fx = fx(
        AiProvider::Anthropic,
        vec![tool_reply("c1"), tool_reply("c2")],
    )
    .await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();
    let (sent, events) = send(ai, e, &p.preview_id, Some("main")).await;
    sent.unwrap();
    let first = next_of(&events);
    let second = ai.ai_continue(e, Some("main"), &id).await.unwrap();
    assert_eq!(
        (first.round, &first.body_text),
        (second.round, &second.body_text)
    );

    let (sent, events) = send(ai, e, &first.preview_id, Some("main")).await;
    sent.unwrap();
    next_of(&events);
    assert_eq!(fx.f.requests().len(), 2);
    let (sent, events) = send(ai, e, &second.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(fx.f.requests().len(), 2);
}

#[tokio::test]
async fn ac21_b_another_window_cannot_end_the_conversation() {
    let fx = fx(AiProvider::Anthropic, vec![tool_reply("c1")]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();
    assert!(!ai.conversation_end(e, Some("w2"), &id));
    let (sent, events) = send(ai, e, &p.preview_id, Some("main")).await;
    sent.unwrap();
    next_of(&events);
    assert!(ai.ai_continue(e, Some("main"), &id).await.is_ok());
}

#[tokio::test]
async fn ac21_b_conversation_is_bound_to_its_engine_and_window() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let e2 = second_engine(&fx, AiProvider::Anthropic).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();

    let (sent, _) = send(ai, &e2.engine, &p.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert_eq!(
        code(ai.ai_continue(&e2.engine, Some("main"), &id).await),
        "ai.conversation_missing"
    );
    let (sent, _) = send(ai, e, &p.preview_id, Some("w2")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert_eq!(
        code(ai.ai_continue(e, Some("w2"), &id).await),
        "ai.conversation_missing"
    );
    assert_eq!(fx.f.requests().len(), 0);
}

#[tokio::test]
async fn ac21_c_ended_conversation_is_gone() {
    let fx = fx(AiProvider::Anthropic, vec![done_reply()]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let p = prepare(ai, e, q(QUESTION)).await.unwrap();
    let id = p.conversation_id.clone().unwrap();
    assert!(ai.conversation_end(e, Some("main"), &id));
    assert!(!ai.conversation_end(e, Some("main"), &id));
    let (sent, _) = send(ai, e, &p.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    assert_eq!(
        code(ai.ai_continue(e, Some("main"), &id).await),
        "ai.conversation_missing"
    );
    assert_eq!(fx.f.requests().len(), 0);
}
