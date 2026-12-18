//! What a conversation and its previews are bound to: the revision, the engine, the
//! window label, ending, the per-window cap, forgetting a window, provider changes
//! between rounds, and plain asks leaving conversations alone.

use sendrook_ai::{AI_MAX_TOKENS, prompt, wire};
use sendrook_engine::CancellationToken;
use sendrook_model::{AiAsk, AiEvent, AiPreview, AiProvider};
use sendrook_test_support::ai::FakeProvider;

use super::support::{
    E, Fx, MAIN, MODEL, QUESTION, W2, awaiting, code, conv, demo, done, ending, fx, must, q, q_in,
    scripted, text, tools, ws_args,
};

/// Q sent once from `"main"`: the conversation id and the `next` it awaits.
async fn awaiting_continue(fx: &Fx) -> (String, AiPreview) {
    let p1 = fx.ask().await;
    let id = conv(&p1);
    (id, awaiting(&fx.send(&p1).await))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_a_preview_of_an_old_revision_expires() {
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&["ok"])]).await;
    let p = fx.ask().await;
    let other = must(fx.prepare(q_in(&conv(&p), QUESTION)).await);
    done(&fx.send(&other).await);
    let before = fx.f.requests().len();
    let (r, events) = fx.try_send(&p, Some(MAIN)).await;
    assert_eq!(code(r), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(fx.f.requests().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_previews_and_conversations_stay_with_engine_and_window() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let (id, next) = awaiting_continue(&fx).await;
    let e2 = E::new().await;
    e2.ready(AiProvider::Anthropic, &fx.f.base_url()).await;
    let before = fx.f.requests().len();

    let (r, events) = (fx)
        .send_on(
            &e2.engine,
            &next.preview_id,
            Some(MAIN),
            CancellationToken::new(),
        )
        .await;
    assert_eq!(code(r), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    let r = fx.a.ai_continue(&e2.engine, Some(MAIN), &id).await;
    assert_eq!(code(r), "ai.conversation_missing");

    let (r, events) = fx.try_send(&next, Some(W2)).await;
    assert_eq!(code(r), "ai.preview_expired");
    assert!(events.is_empty(), "{events:?}");
    let r = fx.a.ai_continue(fx.engine(), Some(W2), &id).await;
    assert_eq!(code(r), "ai.conversation_missing");

    assert_eq!(fx.f.requests().len(), before);
    must(fx.cont(&id).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_c_ending_a_conversation_drops_it_once() {
    let fx = fx(AiProvider::Anthropic, demo).await;
    let (id, next) = awaiting_continue(&fx).await;
    assert!(fx.end(&id));
    assert!(!fx.end(&id));
    let (r, _) = fx.try_send(&next, Some(MAIN)).await;
    assert_eq!(code(r), "ai.preview_expired");
    assert_eq!(code(fx.cont(&id).await), "ai.conversation_missing");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_a_window_keeps_four_conversations() {
    let fx = fx(AiProvider::Anthropic, |_| vec![]).await;
    let mut w2 = vec![];
    for _ in 0..4 {
        w2.push(conv(&must(fx.prepare_from(q(), Some(W2)).await)));
    }
    let mut main = vec![];
    for _ in 0..5 {
        main.push(conv(&fx.ask().await));
    }
    assert_eq!(
        code(fx.prepare(q_in(&main[0], QUESTION)).await),
        "ai.conversation_missing"
    );
    for id in &main[1..] {
        must(fx.prepare(q_in(id, QUESTION)).await);
    }
    for id in &w2 {
        must(fx.prepare_from(q_in(id, QUESTION), Some(W2)).await);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_e_forgetting_a_window_drops_only_its_conversations() {
    let fx = fx(AiProvider::Anthropic, |_| vec![]).await;
    let x = conv(&fx.ask().await);
    let y = conv(&must(fx.prepare_from(q(), Some(W2)).await));
    fx.a.forget_origin(MAIN);
    assert_eq!(
        code(fx.prepare(q_in(&x, QUESTION)).await),
        "ai.conversation_missing"
    );
    must(fx.prepare_from(q_in(&y, QUESTION), Some(W2)).await);
}

/// Points E at a new provider F2 of kind `provider` answering `ok`.
async fn switch(fx: &Fx, provider: AiProvider) -> FakeProvider {
    let f2 = FakeProvider::start(scripted(provider, vec![text(&["ok"])])).await;
    fx.e.ready(provider, &f2.base_url()).await;
    f2
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_a_continue_renders_for_the_new_provider() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![tools(
            "Looking.",
            &[("toolu_1", "list_collections", &ws_args(w))],
        )]
    })
    .await;
    let (id, next) = awaiting_continue(&fx).await;
    let f2 = switch(&fx, AiProvider::OpenAi).await;
    let (r, _) = fx.try_send(&next, Some(MAIN)).await;
    assert_eq!(code(r), "ai.preview_expired");
    let p = must(fx.cont(&id).await);
    assert_eq!(p.provider, AiProvider::OpenAi);
    assert_eq!(p.round, 2);
    assert!(
        p.body_text.contains("\"tool_call_id\":\"toolu_1\""),
        "{}",
        p.body_text
    );
    done(&fx.send(&p).await);
    assert_eq!(f2.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_generated_ollama_ids_carry_over_to_anthropic() {
    let fx = fx(AiProvider::Ollama, |w| {
        vec![tools("", &[("ignored", "list_collections", &ws_args(w))])]
    })
    .await;
    let (id, _) = awaiting_continue(&fx).await;
    let f2 = switch(&fx, AiProvider::Anthropic).await;
    let p = must(fx.cont(&id).await);
    assert!(p.body_text.contains("\"id\":\"call_1\""), "{}", p.body_text);
    assert!(
        p.body_text.contains("\"tool_use_id\":\"call_1\""),
        "{}",
        p.body_text
    );
    let events = fx.send(&p).await;
    assert!(
        !matches!(ending(&events), AiEvent::Failed { .. }),
        "{events:?}"
    );
    assert_eq!(f2.requests().len(), 1);
}

fn plain(question: &str) -> AiAsk {
    AiAsk {
        question: question.into(),
        agent: false,
        ..q()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac39_b_plain_ask_with_tools_is_the_plain_body() {
    let fx = fx(AiProvider::Anthropic, |_| vec![]).await;
    let p = must(fx.prepare(plain(QUESTION)).await);
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
    assert_eq!(p.appended_text, "");
    assert!(!p.body_text.contains("\"tools\""), "{}", p.body_text);
    let want = wire::body(
        AiProvider::Anthropic,
        MODEL,
        &prompt::system("en"),
        &prompt::user(&p.context_text, QUESTION),
        AI_MAX_TOKENS,
    );
    assert_eq!(p.body_text, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac39_c_plain_ask_naming_a_live_conversation_leaves_it_alone() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![
            tools("Looking.", &[("c1", "list_collections", &ws_args(w))]),
            text(&["plain answer"]),
        ]
    })
    .await;
    let (x, _) = awaiting_continue(&fx).await;
    let before = must(fx.cont(&x).await);
    let ask = AiAsk {
        conversation_id: Some(x.clone()),
        ..plain("unrelated")
    };
    let p = must(fx.prepare(ask).await);
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
    done(&fx.send(&p).await);
    let after = must(fx.cont(&x).await);
    assert_eq!(after.body_text, before.body_text);
}
