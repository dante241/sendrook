//! Unit tests of the wire of each provider kind.

use std::collections::BTreeMap;

use sendrook_model::{AiAuthScheme, AiProvider};
use serde_json::Value;

use super::agent::{decode_ndjson, decode_sse};
use super::*;
use crate::prompt;
use crate::{AI_MAX_TOKENS, AI_NDJSON_LINE_LIMIT};
use sendrook_engine::EngineError;

type Headers = Vec<(String, String)>;

fn pairs(list: &[(&str, &str)]) -> Headers {
    list.iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("body is JSON")
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect("JSON object")
        .keys()
        .map(String::as_str)
        .collect()
}

fn code_args(err: &EngineError) -> (&'static str, BTreeMap<String, String>) {
    (err.code(), err.args())
}

fn args(list: &[(&str, &str)]) -> BTreeMap<String, String> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn no_custom() -> BTreeMap<String, String> {
    BTreeMap::new()
}

// ---- AC-05.a: Anthropic / gateway wire ----

#[test]
fn ac05_a_anthropic_and_gateway_body_keys_in_wire_order() {
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let sent = json(&body(p, "m-1", "sys", "usr", 4096));
        assert_eq!(
            keys(&sent),
            ["model", "max_tokens", "system", "messages", "stream"],
            "{p:?}"
        );
        assert_eq!(sent["model"], "m-1");
        assert_eq!(sent["max_tokens"], 4096);
        assert_eq!(sent["system"], "sys");
        assert_eq!(
            sent["messages"],
            serde_json::json!([{"role": "user", "content": "usr"}])
        );
        assert_eq!(sent["stream"], true);
    }
}

#[test]
fn ac05_a_anthropic_body_drops_empty_system_and_keeps_max_tokens() {
    let sent = json(&body(AiProvider::Anthropic, "m-1", "", "ping", 1));
    assert_eq!(keys(&sent), ["model", "max_tokens", "messages", "stream"]);
    assert_eq!(sent["max_tokens"], 1);
}

#[test]
fn ac05_a_gateway_bearer_headers_in_wire_order() {
    let custom = BTreeMap::from([("X-Tenant".to_owned(), "t1".to_owned())]);
    assert_eq!(
        headers(
            AiProvider::Gateway,
            Some("k"),
            AiAuthScheme::Bearer,
            &custom
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("authorization", "Bearer k"),
            ("X-Tenant", "t1"),
        ])
    );
}

#[test]
fn ac05_a_gateway_x_api_key_headers_carry_no_authorization() {
    let custom = BTreeMap::from([("X-Tenant".to_owned(), "t1".to_owned())]);
    assert_eq!(
        headers(
            AiProvider::Gateway,
            Some("k"),
            AiAuthScheme::XApiKey,
            &custom
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("x-api-key", "k"),
            ("X-Tenant", "t1"),
        ])
    );
}

#[test]
fn ac05_a_gateway_custom_headers_follow_key_order() {
    let custom = BTreeMap::from([
        ("X-Tenant".to_owned(), "t1".to_owned()),
        ("X-Route".to_owned(), "r2".to_owned()),
    ]);
    let list = headers(
        AiProvider::Gateway,
        Some("k"),
        AiAuthScheme::Bearer,
        &custom,
    );
    assert_eq!(
        list[list.len() - 2..],
        pairs(&[("X-Route", "r2"), ("X-Tenant", "t1")])[..]
    );
}

#[test]
fn ac05_a_anthropic_headers_in_wire_order() {
    assert_eq!(
        headers(
            AiProvider::Anthropic,
            Some("sk-ant-1"),
            AiAuthScheme::Bearer,
            &no_custom()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("x-api-key", "sk-ant-1"),
        ])
    );
}

#[test]
fn ac05_a_anthropic_sse_events() {
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        assert_eq!(
            decode_sse(
                p,
                "content_block_delta",
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#
            ),
            vec![AiChunk::Delta("Hel".to_owned())],
            "{p:?}"
        );
        assert_eq!(
            decode_sse(p, "message_stop", r#"{"type":"message_stop"}"#),
            vec![AiChunk::Done]
        );
        assert!(decode_sse(p, "ping", r#"{"type":"ping"}"#).is_empty());
        assert_eq!(
            decode_sse(
                p,
                "message_start",
                r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","content":[]}}"#
            ),
            Vec::<AiChunk>::new()
        );
        match decode_sse(
            p,
            "error",
            r#"{"type":"error","error":{"type":"overloaded_error","message":"overloaded"}}"#,
        )
        .as_slice()
        {
            [AiChunk::ProviderError { message }] => assert!(message.contains("overloaded")),
            other => panic!("{p:?}: {other:?}"),
        }
    }
}

#[test]
fn ac05_d_anthropic_custom_base_keeps_its_path_with_or_without_slash() {
    assert_eq!(
        endpoint(AiProvider::Anthropic, Some("http://127.0.0.1:4000/gw")),
        "http://127.0.0.1:4000/gw/v1/messages"
    );
    assert_eq!(
        endpoint(AiProvider::Anthropic, Some("http://127.0.0.1:4000/gw/")),
        "http://127.0.0.1:4000/gw/v1/messages"
    );
    assert_eq!(
        endpoint(AiProvider::Gateway, Some("http://127.0.0.1:4000")),
        "http://127.0.0.1:4000/v1/messages"
    );
}

#[test]
fn ac05_f_anthropic_default_endpoint() {
    assert_eq!(
        endpoint(AiProvider::Anthropic, None),
        "https://api.anthropic.com/v1/messages"
    );
}

// ---- AC-06.a: OpenAI-compatible wire ----

#[test]
fn ac06_a_openai_body_keys_and_messages() {
    let sent = json(&body(
        AiProvider::OpenAi,
        "m-1",
        "sys",
        "usr",
        AI_MAX_TOKENS,
    ));
    assert_eq!(keys(&sent), ["model", "messages", "stream"]);
    assert_eq!(sent["model"], "m-1");
    assert_eq!(
        sent["messages"],
        serde_json::json!([
            {"role": "system", "content": "sys"},
            {"role": "user", "content": "usr"}
        ])
    );
    assert_eq!(sent["stream"], true);
}

#[test]
fn ac06_a_openai_body_drops_empty_system_and_sends_non_default_max_tokens() {
    let sent = json(&body(AiProvider::OpenAi, "m-1", "", "ping", 1));
    assert_eq!(keys(&sent), ["model", "messages", "stream", "max_tokens"]);
    assert_eq!(
        sent["messages"],
        serde_json::json!([{"role": "user", "content": "ping"}])
    );
    assert_eq!(sent["max_tokens"], 1);
}

#[test]
fn ac06_a_openai_headers_bearer_only() {
    assert_eq!(
        headers(
            AiProvider::OpenAi,
            Some("sk-oa-1"),
            AiAuthScheme::XApiKey,
            &no_custom()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("authorization", "Bearer sk-oa-1"),
        ])
    );
}

#[test]
fn ac06_a_openai_sse_events() {
    for event in ["", "message"] {
        assert_eq!(
            decode_sse(
                AiProvider::OpenAi,
                event,
                r#"{"choices":[{"index":0,"delta":{"content":"Hel"}}]}"#
            ),
            vec![AiChunk::Delta("Hel".to_owned())]
        );
        assert_eq!(
            decode_sse(AiProvider::OpenAi, event, "[DONE]"),
            vec![AiChunk::Done]
        );
        assert_eq!(
            decode_sse(
                AiProvider::OpenAi,
                event,
                r#"{"choices":[{"index":0,"delta":{"role":"assistant"}}]}"#
            ),
            Vec::<AiChunk>::new()
        );
    }
}

#[test]
fn ac06_c_openai_compatible_base_keeps_its_path() {
    assert_eq!(
        endpoint(AiProvider::OpenAi, Some("http://127.0.0.1:4000/compat")),
        "http://127.0.0.1:4000/compat/v1/chat/completions"
    );
}

#[test]
fn ac06_d_openai_default_endpoint() {
    assert_eq!(
        endpoint(AiProvider::OpenAi, None),
        "https://api.openai.com/v1/chat/completions"
    );
}

// ---- AC-07.a: Ollama wire ----

#[test]
fn ac07_a_ollama_body_and_headers() {
    let body_text = body(AiProvider::Ollama, "m-1", "sys", "usr", AI_MAX_TOKENS);
    let sent = json(&body_text);
    assert_eq!(keys(&sent), ["model", "messages", "stream"]);
    assert_eq!(
        sent["messages"],
        serde_json::json!([
            {"role": "system", "content": "sys"},
            {"role": "user", "content": "usr"}
        ])
    );
    assert_eq!(sent["stream"], true);

    let ping = json(&body(AiProvider::Ollama, "m-1", "", "ping", 1));
    assert_eq!(keys(&ping), ["model", "messages", "stream", "options"]);
    assert_eq!(ping["options"], serde_json::json!({"num_predict": 1}));

    assert_eq!(
        headers(AiProvider::Ollama, None, AiAuthScheme::Bearer, &no_custom()),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "application/x-ndjson"),
        ])
    );
}

#[test]
fn ac07_a_ndjson_splitter_joins_a_line_cut_across_chunks() {
    let mut split = NdjsonSplitter::default();
    let first = split
        .push(b"{\"message\":{\"content\":\"Hel\"},\"done\":false}\n{\"message\":{\"con")
        .expect("under the limit");
    assert_eq!(first.len(), 1);
    assert_eq!(
        decode_ndjson(&first[0]),
        vec![AiChunk::Delta("Hel".to_owned())]
    );

    let second = split
        .push(b"tent\":\"lo\"},\"done\":false}\n{\"done\":true}")
        .expect("under the limit");
    assert_eq!(second.len(), 1);
    assert_eq!(
        decode_ndjson(&second[0]),
        vec![AiChunk::Delta("lo".to_owned())]
    );

    let last = split.finish().expect("last line without newline");
    assert_eq!(decode_ndjson(&last), vec![AiChunk::Done]);
}

#[test]
fn ac07_a_ndjson_lines_decode() {
    assert_eq!(
        decode_ndjson(
            r#"{"model":"m-1","message":{"role":"assistant","content":"Hel"},"done":false}"#
        ),
        vec![AiChunk::Delta("Hel".to_owned())]
    );
    assert_eq!(
        decode_ndjson(r#"{"model":"m-1","message":{"role":"assistant","content":""},"done":true}"#),
        vec![AiChunk::Done]
    );
}

#[test]
fn ac07_c_ndjson_line_over_one_mib_is_an_error() {
    let mut at_limit = NdjsonSplitter::default();
    assert!(at_limit.push(&vec![b'a'; AI_NDJSON_LINE_LIMIT]).is_ok());

    let mut over = NdjsonSplitter::default();
    assert!(over.push(&vec![b'a'; AI_NDJSON_LINE_LIMIT + 1]).is_err());

    let mut across = NdjsonSplitter::default();
    assert!(across.push(&vec![b'a'; AI_NDJSON_LINE_LIMIT]).is_ok());
    assert!(across.push(b"a").is_err());
}

#[test]
fn ac07_c_ollama_default_endpoint() {
    assert_eq!(
        endpoint(AiProvider::Ollama, None),
        "http://127.0.0.1:11434/api/chat"
    );
}

// ---- AC-13.a–c: status and stream errors ----

#[test]
fn ac13_a_status_errors_by_code() {
    for status in [401, 403] {
        let err = status_error(
            AiProvider::Anthropic,
            status,
            None,
            b"{}",
            "m-1",
            Some("sk-ant-1"),
        );
        assert_eq!(err.code(), "ai.key_invalid", "{status}");
    }
    assert_eq!(
        code_args(&status_error(
            AiProvider::OpenAi,
            404,
            None,
            b"",
            "m-1",
            Some("k")
        )),
        ("ai.model_not_found", args(&[("model", "m-1")]))
    );
    assert_eq!(
        code_args(&status_error(
            AiProvider::Anthropic,
            429,
            Some("7"),
            b"",
            "m-1",
            Some("k")
        )),
        ("ai.rate_limited", args(&[("retry_after", "7")]))
    );
    assert_eq!(
        code_args(&status_error(
            AiProvider::Ollama,
            429,
            None,
            b"",
            "m-1",
            None
        )),
        ("ai.rate_limited", args(&[("retry_after", "0")]))
    );
    let other = status_error(AiProvider::Gateway, 502, None, b"", "m-1", Some("k"));
    assert_eq!(other.code(), "ai.provider_error");
    assert_eq!(other.args()["status"], "502");
}

#[test]
fn ac13_b_provider_error_masks_the_key() {
    assert_eq!(
        code_args(&status_error(
            AiProvider::Anthropic,
            500,
            None,
            br#"{"error":{"message":"boom sk-ant-1"}}"#,
            "m-1",
            Some("sk-ant-1"),
        )),
        (
            "ai.provider_error",
            args(&[("status", "500"), ("message", "boom ***")])
        )
    );
}

#[test]
fn ac13_b_provider_error_message_is_cut_to_512_chars() {
    let long = "é".repeat(2000);
    let body = serde_json::json!({"error": {"message": long}}).to_string();
    let err = status_error(
        AiProvider::OpenAi,
        500,
        None,
        body.as_bytes(),
        "m-1",
        Some("k"),
    );
    let message = &err.args()["message"];
    assert!(
        message.chars().count() <= 512,
        "{}",
        message.chars().count()
    );
    assert!(message.starts_with(&"é".repeat(100)));
}

#[test]
fn ac13_c_mid_stream_errors_decode_as_provider_error() {
    // Per-kind mid-stream error payloads (spec clarification; the shapes fixture::ai sends):
    // OpenAI SSE data `{"error":{"message":…}}`, Ollama NDJSON `{"error":"…"}`.
    match decode_sse(
        AiProvider::OpenAi,
        "",
        r#"{"error":{"message":"overloaded"}}"#,
    )
    .as_slice()
    {
        [AiChunk::ProviderError { message }] => assert!(message.contains("overloaded")),
        other => panic!("{other:?}"),
    }
    match decode_ndjson(r#"{"error":"overloaded"}"#).as_slice() {
        [AiChunk::ProviderError { message }] => assert!(message.contains("overloaded")),
        other => panic!("{other:?}"),
    }
}

// ---- AC-03.e: custom header names ----

#[test]
fn ac03_e_custom_header_names_checked() {
    assert!(check_header("X-Tenant", "t1").is_ok());
    for name in [
        "Authorization",
        "x-api-key",
        "Cookie",
        "Proxy-Authorization",
        "anthropic-version",
        "Content-Type",
        "accept",
        "host",
        "content-length",
        "a b",
        "",
    ] {
        let err = check_header(name, "v").expect_err(name);
        assert_eq!(
            code_args(&err),
            ("ai.header_invalid", args(&[("name", name)])),
            "{name}"
        );
    }
}

// ---- AC-33.b: model list ----

#[test]
fn ac33_b_models_endpoint_and_parse() {
    for p in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
    ] {
        assert_eq!(
            models_endpoint(p, Some("http://127.0.0.1:4000/")),
            "http://127.0.0.1:4000/v1/models",
            "{p:?}"
        );
        assert_eq!(
            parse_models(p, br#"{"data":[{"id":"m-a"},{"id":"m-b"}]}"#),
            Some(vec!["m-a".to_owned(), "m-b".to_owned()])
        );
        assert_eq!(parse_models(p, b"not json"), None);
    }
    assert_eq!(
        models_endpoint(AiProvider::Ollama, None),
        "http://127.0.0.1:11434/api/tags"
    );
    assert_eq!(
        parse_models(AiProvider::Ollama, br#"{"models":[{"name":"llama3.2"}]}"#),
        Some(vec!["llama3.2".to_owned()])
    );
    assert_eq!(parse_models(AiProvider::Ollama, b"not json"), None);
}

// ---- AC-19.b–c: prompt ----

#[test]
fn ac19_b_system_prompt_names_fences_and_reply_locale() {
    let text = prompt::system("vi");
    for fence in ["sendrook-request", "sendrook-assertions", "sendrook-test"] {
        assert!(text.contains(fence), "{fence}");
    }
    assert!(text.contains("Reply in vi."));
}

#[test]
fn ac19_c_user_message_is_context_then_question() {
    assert_eq!(
        prompt::user("CTX line\nmore", "why 500?"),
        "CTX line\nmore\n\nQuestion: why 500?"
    );
}

#[test]
fn ac03_e_custom_header_value_with_a_line_break_is_invalid() {
    assert!(check_header("X-Tenant", "a\tb").is_ok());
    for value in ["t1\r\nCookie: sid=1", "t1\nX: y", "t1\r", "t\u{0}1"] {
        let err = check_header("X-Tenant", value).expect_err(value);
        assert_eq!(
            code_args(&err),
            ("ai.header_invalid", args(&[("name", "X-Tenant")])),
            "{value:?}"
        );
    }
}
