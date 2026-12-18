//! Unit tests of the reply decoder and of the preview store.
//!
//! Covered: an Ollama reply whose last NDJSON line has no trailing newline still
//! yields that line's chunk at the end of the stream; a preview belongs to the
//! engine that prepared it.

use std::sync::Arc;

use super::wire::AiChunk;
use super::{AI_PREVIEWS_MAX, AiLimits, AiService, Decoder};
use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{AiAsk, AiEndpoint, AiProvider};

#[test]
fn ac07_a_ollama_last_line_without_newline_is_decoded_at_the_end() {
    let mut decoder = Decoder::new(AiProvider::Ollama);
    let chunks = decoder
        .push(b"{\"message\":{\"content\":\"Hel\"}}\n{\"message\":{\"content\":\"lo\"}}")
        .unwrap();
    assert_eq!(chunks, [AiChunk::Delta("Hel".into())]);
    assert_eq!(decoder.finish(), Some(AiChunk::Delta("lo".into())));
}

/// Engines A and B (two windows) over one shared state with Ollama on loopback.
fn two_windows() -> (Engine, Engine) {
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let a = Engine::with_shared(Arc::clone(&shared));
    let b = Engine::with_shared(shared);
    let snapshot = a.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.ai.provider = Some(AiProvider::Ollama);
    settings.ai.ollama = AiEndpoint {
        base_url: Some("http://127.0.0.1:11434".into()),
        models: vec!["m-1".into()],
        ..AiEndpoint::default()
    };
    a.set_user_settings_checked(settings, snapshot.revision)
        .unwrap();
    (a, b)
}

fn ask() -> AiAsk {
    AiAsk {
        request_id: None,
        snapshot_id: None,
        include_body: false,
        include_error: false,
        question: "Why?".into(),
        locale: "en".into(),
        conversation_id: None,
        agent: false,
    }
}

#[tokio::test]
async fn a_preview_belongs_to_the_engine_that_prepared_it() {
    let ai = AiService::new(AiLimits::default());
    let (a, b) = two_windows();
    let current = a.user_settings().ai;
    let first = ai.ai_prepare(&a, ask()).await.unwrap().preview_id;
    let second = ai.ai_prepare(&a, ask()).await.unwrap().preview_id;

    let foreign = ai.take_preview(&b, &first, &current);
    assert!(matches!(foreign, Err(EngineError::AiPreviewExpired)));

    let mut of_b = Vec::new();
    for _ in 0..=AI_PREVIEWS_MAX {
        of_b.push(ai.ai_prepare(&b, ask()).await.unwrap().preview_id);
    }
    // B over its cap drops its own oldest preview, never one of A.
    let evicted = ai.take_preview(&b, &of_b[0], &current);
    assert!(matches!(evicted, Err(EngineError::AiPreviewExpired)));
    let newest = ai.take_preview(&b, &of_b[AI_PREVIEWS_MAX], &current);
    assert_eq!(newest.unwrap().preview.preview_id, of_b[AI_PREVIEWS_MAX]);
    for id in [first, second] {
        assert_eq!(
            ai.take_preview(&a, &id, &current)
                .unwrap()
                .preview
                .preview_id,
            id
        );
    }
}
