//! Masking on insert: tool results and call args are masked once, questions and
//! earlier results go out as stored, nothing reaches the log or History.

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{AiEvent, AiProvider, HistoryQuery};
use sendrook_test_support::trace;
use serde_json::json;

use super::{JWT, QUESTION, W, calls, demo, details, rig, run, tools};
use crate::ai_support::ANT_KEY;

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_no_jwt_leaves_and_results_show_the_mask() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(rounds.len(), 4);
    for r in fx.f.requests() {
        assert!(!String::from_utf8_lossy(&r.body).contains(JWT));
    }
    let mut all = Vec::new();
    for r in &rounds {
        assert!(!r.sent.body_text.contains(JWT), "{}", r.sent.body_text);
        assert!(
            !r.sent.appended_text.contains(JWT),
            "{}",
            r.sent.appended_text
        );
        all.extend(details(&r.events));
    }
    assert_eq!(all.len(), 3);
    for d in &all {
        assert!(!d.contains(JWT), "{d}");
    }
    assert!(all[1].contains("***"), "{}", all[1]);
    assert!(all[2].contains("***"), "{}", all[2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_call_args_are_masked_in_the_event_only() {
    let args = json!({"workspace": W, "request_id": JWT});
    let reply = tools("", &[("c1", "get_request", &args.to_string())]);
    let (fx, t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    let c = calls(&rounds[0].events);
    assert_eq!(c.len(), 1);
    assert!(c[0].2.contains("***"), "{}", c[0].2);
    assert!(!c[0].2.contains(JWT), "{}", c[0].2);
    assert_eq!(t.seen()[0].args, args);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_an_earlier_result_is_sent_again_as_stored() {
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    let c1 = &details(&rounds[0].events)[0];
    let encoded = serde_json::to_string(c1).unwrap();
    let encoded = &encoded[1..encoded.len() - 1];
    let bodies: Vec<String> = (fx.f.requests().iter())
        .map(|r| String::from_utf8(r.body.clone()).unwrap())
        .collect();
    assert_eq!(bodies.len(), 4);
    for body in &bodies[1..] {
        assert!(body.contains(encoded), "{body}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_question_is_sent_verbatim() {
    let question = "token abc and key 123";
    let (fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let rounds = run(&fx, question).await;
    assert!(rounds[0].sent.body_text.contains(question));
    let first = String::from_utf8(fx.f.requests()[0].body.clone()).unwrap();
    assert!(first.contains(question), "{first}");
}

async fn history_count(engine: &sendrook_engine::Engine) -> usize {
    engine.history_idle().await;
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 500,
    };
    engine.history_list(query).await.unwrap().entries.len()
}

/// Moves `fx` to an engine that keeps History (a data folder under `dir`), with W
/// open and F set up again.
async fn with_history(fx: &mut super::Fx, dir: &std::path::Path) {
    let options = SharedOptions {
        settings_path: Some(dir.join("settings.json")),
        data_dir: Some(dir.join("data")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    fx.m.engine = Engine::with_shared(EngineShared::new(options).unwrap());
    fx.m.engine.open_workspace(&fx.root).await.unwrap();
    fx.m.enable(AiProvider::Anthropic, &fx.f.base_url());
    fx.m.set_key(AiProvider::Anthropic, ANT_KEY).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_e_log_and_history_hold_nothing_of_the_rounds() {
    let question = "unique agent question qzv 12e";
    let (mut fx, _t) = rig(AiProvider::Anthropic, demo()).await;
    let dir = tempfile::tempdir().unwrap();
    with_history(&mut fx, dir.path()).await;
    fx.m.send(fx.shop.post_json).await;
    let before = history_count(&fx.m.engine).await;
    assert!(before >= 1, "history is off");

    let mark = trace::mark();
    let rounds = run(&fx, question).await;
    let log = trace::since(mark);
    assert!(matches!(
        rounds.last().and_then(|r| r.events.last()),
        Some(AiEvent::Done { .. })
    ));
    for needle in [JWT, question, "Login returned"] {
        assert!(!log.contains(needle), "log holds {needle}");
    }
    for r in &rounds {
        assert!(!log.contains(&r.sent.body_text), "log holds a body_text");
        for d in details(&r.events) {
            assert!(!d.is_empty(), "a detail is empty");
            assert!(!log.contains(&d), "log holds {d}");
        }
    }
    assert_eq!(history_count(&fx.m.engine).await, before);
}
