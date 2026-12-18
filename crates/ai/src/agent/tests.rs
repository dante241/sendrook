//! Unit tests of the conversation store: prepare without a send, ids, caps, keys
//! (engine, window) and the checks of the agent path.

use std::sync::Arc;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{AiAsk, AiEndpoint, AiPreview, AiProvider};
use serde_json::{Value, json};

use crate::{AiLimits, AiService, prompt, wire};

const QUESTION: &str = "find the login request and try it";
const NAMES: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

struct FakeTools;

impl Tools for FakeTools {
    fn list(&self) -> Vec<ToolDef> {
        (NAMES.iter())
            .map(|name| ToolDef {
                name: (*name).to_owned(),
                title: format!("T {name}"),
                description: format!("D {name}"),
                input_schema: json!({"type": "object", "properties": {}}),
                output_schema: json!({"type": "object"}),
                annotations: json!({"readOnlyHint": true}),
            })
            .collect()
    }

    fn call(&self, _: &str, _: Value, _: CallCx) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        Box::pin(async {
            Ok(ToolResult {
                structured: json!({}),
                is_error: false,
            })
        })
    }
}

fn a() -> AiService {
    AiService::new(AiLimits::default()).with_tools(Arc::new(FakeTools))
}

/// An engine whose AI kind is `provider`, aimed at a loopback base, model `m1`.
fn engine(provider: AiProvider) -> Engine {
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    let engine = Engine::with_shared(shared);
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.ai.provider = Some(provider);
    let endpoint = AiEndpoint {
        base_url: Some("http://127.0.0.1:9".into()),
        models: vec!["m1".into()],
        ..AiEndpoint::default()
    };
    match provider {
        AiProvider::Anthropic => settings.ai.anthropic = endpoint,
        AiProvider::OpenAi => settings.ai.openai = endpoint,
        AiProvider::Ollama => settings.ai.ollama = endpoint,
        AiProvider::Gateway => unreachable!("not used here"),
    }
    engine
        .set_user_settings_checked(settings, snapshot.revision)
        .unwrap();
    engine
}

fn q(question: &str, conversation_id: Option<&str>) -> AiAsk {
    AiAsk {
        request_id: None,
        snapshot_id: None,
        include_body: false,
        include_error: false,
        question: question.into(),
        locale: "en".into(),
        conversation_id: conversation_id.map(str::to_owned),
        agent: true,
    }
}

async fn prepare(
    ai: &AiService,
    e: &Engine,
    origin: &str,
    ask: AiAsk,
) -> Result<AiPreview, EngineError> {
    ai.ai_prepare_from(e, ask, Some(origin.into())).await
}

async fn open(ai: &AiService, e: &Engine, origin: &str) -> String {
    let p = prepare(ai, e, origin, q(QUESTION, None)).await.unwrap();
    p.conversation_id.expect("conversation id")
}

fn code<T: std::fmt::Debug>(result: Result<T, EngineError>) -> &'static str {
    result.expect_err("an error").code()
}

fn keys(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).unwrap();
    value.as_object().unwrap().keys().cloned().collect()
}

#[tokio::test]
async fn ac15_a_without_tools_agent_is_unavailable() {
    let a0 = AiService::new(AiLimits::default());
    let e = engine(AiProvider::Anthropic);
    assert_eq!(
        code(prepare(&a0, &e, "main", q(QUESTION, None)).await),
        "ai.tools_unavailable"
    );
    let id = "0123456789abcdef0123456789abcdef";
    assert_eq!(
        code(a0.ai_continue(&e, Some("main"), id).await),
        "ai.tools_unavailable"
    );
    let one_shot = AiAsk {
        agent: false,
        ..q(QUESTION, None)
    };
    assert!(prepare(&a0, &e, "main", one_shot).await.is_ok());
}

#[tokio::test]
async fn ac10_a_first_prepare_opens_round_one() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let p = prepare(&ai, &e, "main", q(QUESTION, None)).await.unwrap();
    let id = p.conversation_id.as_deref().unwrap();
    assert_eq!(id.len(), 32, "{id}");
    assert!(
        id.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{id}"
    );
    assert_eq!(p.round, 1);
    assert_eq!(p.appended_text, prompt::user(&p.context_text, QUESTION));
}

#[tokio::test]
async fn ac10_c_unknown_conversation_and_blank_question() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let unknown = q(QUESTION, Some("ffffffffffffffffffffffffffffffff"));
    assert_eq!(
        code(prepare(&ai, &e, "main", unknown).await),
        "ai.conversation_missing"
    );
    assert_eq!(
        code(prepare(&ai, &e, "main", q("  ", None)).await),
        "ai.question_empty"
    );
}

#[tokio::test]
async fn ac04_d_agent_body_keys_and_tools_order() {
    let ai = a();
    for (provider, expected) in [
        (
            AiProvider::Anthropic,
            &[
                "model",
                "max_tokens",
                "system",
                "messages",
                "tools",
                "stream",
            ][..],
        ),
        (
            AiProvider::OpenAi,
            &["model", "messages", "tools", "stream"][..],
        ),
        (
            AiProvider::Ollama,
            &["model", "messages", "tools", "stream"][..],
        ),
    ] {
        let e = engine(provider);
        let p = prepare(&ai, &e, "main", q(QUESTION, None)).await.unwrap();
        assert_eq!(keys(&p.body_text), expected, "{provider:?}");
        let value: Value = serde_json::from_str(&p.body_text).unwrap();
        let names: Vec<&str> = (value["tools"].as_array().unwrap().iter())
            .map(|t| {
                t.get("name")
                    .or_else(|| t.pointer("/function/name"))
                    .and_then(Value::as_str)
                    .unwrap()
            })
            .collect();
        assert_eq!(names, NAMES, "{provider:?}");
    }
}

#[tokio::test]
async fn ac39_b_one_shot_preview_with_tools_stays_one_shot() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let ask = AiAsk {
        agent: false,
        ..q(QUESTION, None)
    };
    let p = prepare(&ai, &e, "main", ask).await.unwrap();
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
    assert_eq!(p.appended_text, "");
    assert!(!p.body_text.contains("\"tools\""), "{}", p.body_text);
    let expected = wire::body(
        AiProvider::Anthropic,
        "m1",
        &prompt::system("en"),
        &prompt::user(&p.context_text, QUESTION),
        4096,
    );
    assert_eq!(p.body_text, expected);
}

#[tokio::test]
async fn ac18_a_too_long_new_question_makes_no_conversation() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let first = open(&ai, &e, "main").await;
    let long = "a".repeat(600_000);
    let err = prepare(&ai, &e, "main", q(&long, None))
        .await
        .expect_err("too long");
    assert_eq!(err.code(), "ai.conversation_too_long");
    assert_eq!(err.args().get("limit").map(String::as_str), Some("524288"));
    for _ in 0..3 {
        open(&ai, &e, "main").await;
    }
    assert!(
        prepare(&ai, &e, "main", q(QUESTION, Some(&first)))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn ac18_a_a_body_of_exactly_the_limit_is_kept_one_byte_more_is_too_long() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let base = prepare(&ai, &e, "main", q("a", None)).await.unwrap();
    let fill = 1 + crate::AI_CONVERSATION_BYTES - base.body_text.len();
    let at = prepare(&ai, &e, "main", q(&"a".repeat(fill), None))
        .await
        .unwrap();
    assert_eq!(at.body_text.len(), crate::AI_CONVERSATION_BYTES);
    assert_eq!(
        code(prepare(&ai, &e, "main", q(&"a".repeat(fill + 1), None)).await),
        "ai.conversation_too_long"
    );
}

#[tokio::test]
async fn ac21_d_fifth_conversation_of_a_window_drops_its_oldest() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let mut w2 = Vec::new();
    for _ in 0..4 {
        w2.push(open(&ai, &e, "w2").await);
    }
    let mut main = Vec::new();
    for _ in 0..5 {
        main.push(open(&ai, &e, "main").await);
    }
    assert_eq!(
        code(prepare(&ai, &e, "main", q(QUESTION, Some(&main[0]))).await),
        "ai.conversation_missing"
    );
    for id in &main[1..] {
        assert!(
            prepare(&ai, &e, "main", q(QUESTION, Some(id)))
                .await
                .is_ok()
        );
    }
    for id in &w2 {
        assert!(prepare(&ai, &e, "w2", q(QUESTION, Some(id))).await.is_ok());
    }
}

#[tokio::test]
async fn ac21_e_forget_origin_drops_only_that_window() {
    let ai = a();
    let e = engine(AiProvider::Anthropic);
    let x = open(&ai, &e, "main").await;
    let y = open(&ai, &e, "w2").await;
    ai.forget_origin("main");
    assert_eq!(
        code(prepare(&ai, &e, "main", q(QUESTION, Some(&x))).await),
        "ai.conversation_missing"
    );
    assert!(prepare(&ai, &e, "w2", q(QUESTION, Some(&y))).await.is_ok());
}
