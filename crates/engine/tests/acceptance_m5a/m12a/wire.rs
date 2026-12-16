//! What goes on the wire per kind, through `sendrook_engine::ai::{wire, prompt}` and
//! through provider P: endpoint, body (key order), headers (wire order), SSE / NDJSON
//! decoding, status errors, one-turn prompts.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-05.a | `ac05_a_anthropic_wire_body_headers_and_sse` |
//! | AC-05.b | `ac05_b_anthropic_through_p_sends_the_preview_body` |
//! | AC-05.c | `ac05_c_gateway_bearer_through_p` |
//! | AC-05.d | `ac05_d_gateway_x_api_key_and_anthropic_custom_base` |
//! | AC-05.e | `ac05_e_gateway_preview_shows_routing_header_and_masks_key` |
//! | AC-05.f | `ac05_f_anthropic_default_endpoint` |
//! | AC-06.a | `ac06_a_openai_wire_body_and_sse` |
//! | AC-06.b, c | `ac06_b_openai_through_p`, `ac06_c_openai_compatible_base_path` |
//! | AC-06.d | `ac06_d_openai_default_endpoint` |
//! | AC-07.a | `ac07_a_ollama_ndjson_splitter_and_decode` |
//! | AC-07.b | `ac07_b_ollama_through_p` |
//! | AC-07.c | `ac07_c_ollama_line_over_limit_and_default_endpoint` |
//! | AC-13.a | `ac13_a_status_errors` |
//! | AC-13.b | `ac13_b_status_errors_through_p` |
//! | AC-13.c | `ac13_c_error_mid_stream_fails` |
//! | AC-13.d | `ac13_d_closed_port_is_unreachable` |
//! | AC-19.a | `ac19_a_second_question_carries_no_earlier_reply` |
//! | AC-19.b | `ac19_b_system_names_the_fences_and_the_locale` |
//! | AC-19.c | `ac19_c_user_message_is_context_then_question` |
//! | AC-19.d | `ac19_d_blank_question_is_refused` |

use std::collections::BTreeMap;

use sendrook_engine::ai::wire::{self, AiChunk, NdjsonSplitter};
use sendrook_engine::ai::{prompt, wire::decode_sse};
use sendrook_engine::fixture::ai::{FakeScript, closed_port};
use sendrook_engine::{AI_MAX_TOKENS, AI_MESSAGE_LIMIT, AI_NDJSON_LINE_LIMIT, ANTHROPIC_VERSION};
use sendrook_model::{AiAuthScheme, AiProvider};
use serde_json::{Value, json};

use super::support::{
    ANT_KEY, GW_KEY, ask, body_text, deltas, done, fail, failed, header, must, only, ready,
    ready_with, script, workspace_w,
};

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    (list.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Keys of `body` (a JSON object) in the order they appear in its text.
fn key_order(body: &str, keys: &[&str]) -> Vec<usize> {
    (keys.iter())
        .map(|k| {
            body.find(&format!("\"{k}\""))
                .unwrap_or_else(|| panic!("no {k} in {body}"))
        })
        .collect()
}

fn assert_in_order(body: &str, keys: &[&str]) {
    let at = key_order(body, keys);
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "keys {keys:?} not in order: {body}"
    );
}

fn tenant() -> BTreeMap<String, String> {
    BTreeMap::from([("X-Tenant".to_owned(), "t1".to_owned())])
}

// ---------------------------------------------------------------- AC-05

#[test]
fn ac05_a_anthropic_wire_body_headers_and_sse() {
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let body = wire::body(p, "m-1", "sys", "usr", 4096);
        assert_in_order(
            &body,
            &["model", "max_tokens", "system", "messages", "stream"],
        );
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            v,
            json!({"model": "m-1", "max_tokens": 4096, "system": "sys",
                   "messages": [{"role": "user", "content": "usr"}], "stream": true})
        );
        let delta = r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#;
        assert_eq!(
            decode_sse(p, "content_block_delta", delta),
            Some(AiChunk::Delta("Hel".into()))
        );
        assert_eq!(
            decode_sse(p, "message_stop", r#"{"type":"message_stop"}"#),
            Some(AiChunk::Done)
        );
        assert_eq!(decode_sse(p, "ping", r#"{"type":"ping"}"#), None);
        assert_eq!(
            decode_sse(
                p,
                "message_start",
                r#"{"type":"message_start","message":{}}"#
            ),
            None
        );
        assert_eq!(
            decode_sse(
                p,
                "error",
                r#"{"type":"error","error":{"message":"overloaded"}}"#
            ),
            Some(AiChunk::ProviderError {
                message: "overloaded".into()
            })
        );
    }
    assert_eq!(ANTHROPIC_VERSION, "2023-06-01");
    assert_eq!(AI_MAX_TOKENS, 4096);
    assert_eq!(
        wire::headers(
            AiProvider::Gateway,
            Some("k"),
            AiAuthScheme::Bearer,
            &tenant()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("authorization", "Bearer k"),
            ("X-Tenant", "t1"),
        ])
    );
    assert_eq!(
        wire::headers(
            AiProvider::Gateway,
            Some("k"),
            AiAuthScheme::XApiKey,
            &tenant()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("x-api-key", "k"),
            ("X-Tenant", "t1"),
        ])
    );
    assert_eq!(
        wire::headers(
            AiProvider::Anthropic,
            Some("k"),
            AiAuthScheme::Bearer,
            &BTreeMap::new()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("anthropic-version", "2023-06-01"),
            ("x-api-key", "k"),
        ])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_anthropic_through_p_sends_the_preview_body() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let preview = w.ask_q("hi").await;
    let (r, events) = w.send_preview(&preview.preview_id).await;
    must(r);
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "accept"), Some("text/event-stream"));
    assert_eq!(header(&got, "content-type"), Some("application/json"));
    assert_eq!(got.body, preview.body_text.as_bytes());
    assert_eq!(deltas(&events), ["Hel", "lo"]);
    assert_eq!(done(&events).text, "Hello");
    assert_eq!(events.len(), 3, "{events:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_gateway_bearer_through_p() {
    let (w, p) = ready(AiProvider::Gateway).await;
    let (preview, result) = w.round("hi").await;
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-gw-1"));
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));
    assert_eq!(got.body, preview.body_text.as_bytes());
    assert_eq!(result.text, "Hello");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_gateway_x_api_key_and_anthropic_custom_base() {
    let (w, p) = ready(AiProvider::Gateway).await;
    must(w.e.update(|s| s.ai.gateway.auth_scheme = AiAuthScheme::XApiKey));
    w.round("hi").await;
    let got = only(&p);
    assert_eq!(header(&got, "x-api-key"), Some(GW_KEY));
    assert_eq!(header(&got, "authorization"), None);

    let gw = FakeScript {
        prefix: "/gw".into(),
        ..script(AiProvider::Anthropic)
    };
    for slash in ["", "/"] {
        let (w, p) = ready_with(AiProvider::Anthropic, gw.clone()).await;
        w.e.enable(AiProvider::Anthropic, &format!("{}{slash}", p.base_url()));
        let (preview, result) = w.round("hi").await;
        let got = only(&p);
        assert_eq!(got.path, "/gw/v1/messages", "base ending {slash:?}");
        assert_eq!(got.body, preview.body_text.as_bytes());
        assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
        assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
        assert_eq!(result.text, "Hello");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_gateway_preview_shows_routing_header_and_masks_key() {
    let (w, _p) = ready(AiProvider::Gateway).await;
    let preview = w.ask_q("hi").await;
    assert!(
        preview
            .headers
            .contains(&("X-Tenant".to_owned(), "t1".to_owned())),
        "{:?}",
        preview.headers
    );
    let auth = (preview.headers.iter())
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.as_str());
    assert!(
        auth.is_some_and(|v| v.contains("***")),
        "{:?}",
        preview.headers
    );
    let json = serde_json::to_string(&preview).unwrap();
    assert!(!json.contains(GW_KEY), "{json}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_anthropic_default_endpoint() {
    assert_eq!(
        wire::endpoint(AiProvider::Anthropic, None),
        "https://api.anthropic.com/v1/messages"
    );
    let w = workspace_w().await;
    must(w.e.update(|s| {
        s.ai.provider = Some(AiProvider::Anthropic);
        s.ai.anthropic.models = vec!["m-1".into()];
    }));
    let preview = w.ask_q("hi").await;
    assert_eq!(preview.endpoint, "https://api.anthropic.com/v1/messages");
}

// ---------------------------------------------------------------- AC-06

#[test]
fn ac06_a_openai_wire_body_and_sse() {
    let body = wire::body(AiProvider::OpenAi, "m-1", "sys", "usr", AI_MAX_TOKENS);
    assert_in_order(&body, &["model", "messages", "stream"]);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        v,
        json!({"model": "m-1", "messages": [{"role": "system", "content": "sys"},
               {"role": "user", "content": "usr"}], "stream": true})
    );
    let one: Value =
        serde_json::from_str(&wire::body(AiProvider::OpenAi, "m-1", "", "ping", 1)).unwrap();
    assert_eq!(one["max_tokens"], 1);
    assert_eq!(
        one["messages"],
        json!([{"role": "user", "content": "ping"}])
    );
    let p = AiProvider::OpenAi;
    assert_eq!(
        decode_sse(p, "", r#"{"choices":[{"delta":{"content":"Hel"}}]}"#),
        Some(AiChunk::Delta("Hel".into()))
    );
    assert_eq!(decode_sse(p, "", "[DONE]"), Some(AiChunk::Done));
    assert_eq!(
        decode_sse(p, "", r#"{"choices":[{"delta":{"role":"assistant"}}]}"#),
        None
    );
    assert_eq!(
        wire::headers(p, Some("k"), AiAuthScheme::Bearer, &BTreeMap::new()),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
            ("authorization", "Bearer k"),
        ])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_openai_through_p() {
    let (w, p) = ready(AiProvider::OpenAi).await;
    let (preview, result) = w.round("hi").await;
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/chat/completions")
    );
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-oa-1"));
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(got.body, preview.body_text.as_bytes());
    assert_eq!(result.text, "Hello");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_openai_compatible_base_path() {
    let compat = FakeScript {
        prefix: "/compat".into(),
        ..script(AiProvider::OpenAi)
    };
    let (w, p) = ready_with(AiProvider::OpenAi, compat).await;
    assert!(p.base_url().ends_with("/compat"), "{}", p.base_url());
    let (preview, result) = w.round("hi").await;
    let got = only(&p);
    assert_eq!(got.path, "/compat/v1/chat/completions");
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-oa-1"));
    assert_eq!(got.body, preview.body_text.as_bytes());
    assert_eq!(result.text, "Hello");
}

#[test]
fn ac06_d_openai_default_endpoint() {
    assert_eq!(
        wire::endpoint(AiProvider::OpenAi, None),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        wire::endpoint(AiProvider::OpenAi, Some("http://127.0.0.1:9/compat/")),
        "http://127.0.0.1:9/compat/v1/chat/completions"
    );
}

// ---------------------------------------------------------------- AC-07

#[test]
fn ac07_a_ollama_ndjson_splitter_and_decode() {
    let mut s = NdjsonSplitter::default();
    assert_eq!(
        s.push(b"{\"a\":1}\n{\"b\"").unwrap(),
        vec!["{\"a\":1}".to_owned()]
    );
    assert_eq!(s.push(b":2}\n").unwrap(), vec!["{\"b\":2}".to_owned()]);
    assert_eq!(s.push(b"{\"c\"").unwrap(), Vec::<String>::new());
    assert_eq!(s.finish().as_deref(), Some("{\"c\""));
    assert_eq!(
        wire::decode_ndjson(r#"{"message":{"content":"Hel"},"done":false}"#),
        Some(AiChunk::Delta("Hel".into()))
    );
    assert_eq!(wire::decode_ndjson(r#"{"done":true}"#), Some(AiChunk::Done));

    let body = wire::body(AiProvider::Ollama, "m-1", "sys", "usr", AI_MAX_TOKENS);
    assert_in_order(&body, &["model", "messages", "stream"]);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        v,
        json!({"model": "m-1", "messages": [{"role": "system", "content": "sys"},
               {"role": "user", "content": "usr"}], "stream": true})
    );
    let one: Value =
        serde_json::from_str(&wire::body(AiProvider::Ollama, "m-1", "", "ping", 1)).unwrap();
    assert_eq!(one["options"], json!({"num_predict": 1}));
    assert_eq!(
        wire::headers(
            AiProvider::Ollama,
            None,
            AiAuthScheme::Bearer,
            &BTreeMap::new()
        ),
        pairs(&[
            ("content-type", "application/json"),
            ("accept", "application/x-ndjson"),
        ])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_ollama_through_p() {
    let (w, p) = ready(AiProvider::Ollama).await;
    let (preview, result) = w.round("hi").await;
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/api/chat")
    );
    assert_eq!(header(&got, "authorization"), None);
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(header(&got, "accept"), Some("application/x-ndjson"));
    assert_eq!(got.body, preview.body_text.as_bytes());
    assert_eq!(result.text, "Hello");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_ollama_line_over_limit_and_default_endpoint() {
    let mut s = NdjsonSplitter::default();
    assert!(s.push(&vec![b'x'; AI_NDJSON_LINE_LIMIT + 1]).is_err());
    assert_eq!(
        wire::endpoint(AiProvider::Ollama, None),
        "http://127.0.0.1:11434/api/chat"
    );

    let long = FakeScript {
        deltas: vec!["x".repeat(AI_NDJSON_LINE_LIMIT + 1)],
        ..script(AiProvider::Ollama)
    };
    let (w, _p) = ready_with(AiProvider::Ollama, long).await;
    let preview = w.ask_q("hi").await;
    let (r, events) = w.send_preview(&preview.preview_id).await;
    must(r);
    let (code, detail) = failed(&events);
    assert_eq!(code, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("200"));
}

// ---------------------------------------------------------------- AC-13

#[test]
fn ac13_a_status_errors() {
    let e = |status, retry: Option<&str>, body: &[u8]| {
        let e = wire::status_error(
            AiProvider::Anthropic,
            status,
            retry,
            body,
            "m-1",
            Some(ANT_KEY),
        );
        (e.code(), e.args())
    };
    assert_eq!(e(401, None, b"").0, "ai.key_invalid");
    assert_eq!(e(403, None, b"").0, "ai.key_invalid");
    assert_eq!(
        e(404, None, b""),
        (
            "ai.model_not_found",
            super::support::args(&[("model", "m-1")])
        )
    );
    assert_eq!(
        e(429, Some("7"), b""),
        (
            "ai.rate_limited",
            super::support::args(&[("retry_after", "7")])
        )
    );
    assert_eq!(
        e(429, None, b""),
        (
            "ai.rate_limited",
            super::support::args(&[("retry_after", "0")])
        )
    );
    assert_eq!(
        e(500, None, br#"{"error":{"message":"boom sk-ant-1"}}"#),
        (
            "ai.provider_error",
            super::support::args(&[("status", "500"), ("message", "boom ***")])
        )
    );
    let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "m".repeat(2000));
    let (code, args) = e(502, None, long.as_bytes());
    assert_eq!(code, "ai.provider_error");
    let message = &args["message"];
    assert!(
        !message.is_empty() && message.chars().count() <= AI_MESSAGE_LIMIT,
        "{} chars",
        message.chars().count()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_status_errors_through_p() {
    type Case = (
        u16,
        Option<u64>,
        Option<&'static str>,
        &'static str,
        Vec<(&'static str, &'static str)>,
    );
    let boom = r#"{"error":{"message":"boom sk-ant-1"}}"#;
    let cases: Vec<Case> = vec![
        (401, None, None, "ai.key_invalid", vec![]),
        (403, None, None, "ai.key_invalid", vec![]),
        (
            404,
            None,
            None,
            "ai.model_not_found",
            vec![("model", "m-1")],
        ),
        (
            429,
            Some(7),
            None,
            "ai.rate_limited",
            vec![("retry_after", "7")],
        ),
        (
            429,
            None,
            None,
            "ai.rate_limited",
            vec![("retry_after", "0")],
        ),
        (
            500,
            None,
            Some(boom),
            "ai.provider_error",
            vec![("status", "500"), ("message", "boom ***")],
        ),
    ];
    for (status, retry_after, body, code, want) in cases {
        let s = FakeScript {
            status,
            retry_after,
            error_body: body.map(str::to_owned),
            ..script(AiProvider::Anthropic)
        };
        let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
        let preview = w.ask_q("hi").await;
        let (r, events) = w.send_preview(&preview.preview_id).await;
        must(r);
        let (got, detail) = failed(&events);
        assert_eq!(got, code, "status {status}");
        for (k, v) in want {
            assert_eq!(
                detail.get(k).map(String::as_str),
                Some(v),
                "status {status} {k}"
            );
        }
        assert!(!format!("{events:?}").contains(ANT_KEY), "status {status}");
    }

    let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "m".repeat(2000));
    let s = FakeScript {
        status: 500,
        error_body: Some(long),
        ..script(AiProvider::Anthropic)
    };
    let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
    let preview = w.ask_q("hi").await;
    let (_, events) = w.send_preview(&preview.preview_id).await;
    let (_, detail) = failed(&events);
    assert!(detail["message"].chars().count() <= AI_MESSAGE_LIMIT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_error_mid_stream_fails() {
    for provider in [
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let s = FakeScript {
            error_mid_stream: true,
            ..script(provider)
        };
        let (w, _p) = ready_with(provider, s).await;
        let preview = w.ask_q("hi").await;
        let (r, events) = w.send_preview(&preview.preview_id).await;
        must(r);
        assert_eq!(
            deltas(&events).first().map(String::as_str),
            Some("Hel"),
            "{provider:?}"
        );
        assert_eq!(failed(&events).0, "ai.provider_error", "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_closed_port_is_unreachable() {
    let w = workspace_w().await;
    let base = format!("http://127.0.0.1:{}", closed_port());
    w.ready(AiProvider::Anthropic, &base).await;
    let preview = w.ask_q("hi").await;
    let (r, events) = w.send_preview(&preview.preview_id).await;
    must(r);
    let (code, detail) = failed(&events);
    assert_eq!(code, "ai.unreachable");
    assert_eq!(
        detail.get("endpoint").map(String::as_str),
        Some(preview.endpoint.as_str())
    );
    let cause = detail.get("cause").cloned().unwrap_or_default();
    assert!(cause.starts_with("http."), "cause {cause}");
}

// ---------------------------------------------------------------- AC-19

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_second_question_carries_no_earlier_reply() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let (_, first) = w.round("hi").await;
    assert_eq!(first.text, "Hello");
    let (second, _) = w.round("again").await;
    assert!(!second.body_text.contains("Hello"), "{}", second.body_text);
    let got = p.requests();
    assert_eq!(got.len(), 2);
    assert!(!body_text(&got[1]).contains("Hello"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_system_names_the_fences_and_the_locale() {
    for locale in ["en", "vi"] {
        let system = prompt::system(locale);
        for fence in ["sendrook-request", "sendrook-assertions", "sendrook-test"] {
            assert!(system.contains(fence), "{locale}: {system}");
        }
        assert!(system.contains(&format!("Reply in {locale}.")), "{system}");
    }
    let w = workspace_w().await;
    for (provider, base) in [
        (AiProvider::Anthropic, "http://127.0.0.1:9"),
        (AiProvider::OpenAi, "http://127.0.0.1:9"),
        (AiProvider::Ollama, "http://127.0.0.1:9"),
    ] {
        w.e.enable(provider, base);
        let preview = must(
            w.prepare(sendrook_model::AiAsk {
                locale: "vi".into(),
                ..ask(None, None, "hi")
            })
            .await,
        );
        let v: Value = serde_json::from_str(&preview.body_text).unwrap();
        let system = if provider == AiProvider::Anthropic {
            v["system"].clone()
        } else {
            v["messages"][0]["content"].clone()
        };
        if provider != AiProvider::Anthropic {
            assert_eq!(v["messages"][0]["role"], "system", "{provider:?}");
        }
        assert_eq!(system, json!(prompt::system("vi")), "{provider:?}");
        assert!(preview.body_text.contains("Reply in vi."), "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_user_message_is_context_then_question() {
    assert_eq!(prompt::user("ctx", "q?"), "ctx\n\nQuestion: q?");
    let w = workspace_w().await;
    w.ready(AiProvider::OpenAi, "http://127.0.0.1:9").await;
    let v = w.send(w.post_json).await;
    let preview = must(
        w.prepare(ask(Some(w.post_json), Some(v.snapshot_id), "Why?"))
            .await,
    );
    let body: Value = serde_json::from_str(&preview.body_text).unwrap();
    let user = body["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(user["role"], "user");
    assert_eq!(
        user["content"],
        json!(format!("{}\n\nQuestion: Why?", preview.context_text))
    );
    assert_eq!(
        user["content"],
        json!(prompt::user(&preview.context_text, "Why?"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_blank_question_is_refused() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    let (code, _) = fail(w.prepare(ask(None, None, "   ")).await);
    assert_eq!(code, "ai.question_empty");
    assert!(p.requests().is_empty());
}
