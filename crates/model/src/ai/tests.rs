//! Serde shape of the assistant model: provider kinds, auth schemes, `UserSettings.ai`,
//! the `Ai` secret scope, stream events and answer segments.
//!
//! Clause map:
//! - AC-01.a: `AiProvider` and `AiAuthScheme` strings, `as_str`, default `Bearer`
//! - AC-01.b: settings without `ai` read as `AiSettings::default()` and write no `ai`;
//!   only `provider` is written when nothing else differs from the default
//! - AC-01.c: `SecretScope::Ai {provider}` JSON (the `secret_key` half is a runner test)
//! - AC-01.d: `AiEvent` / `AiSegment` tag `type`, `AiArtifactKind` snake_case
//! - AC-01.e: gateway round-trip, sorted `custom_headers`, default `auth_scheme`, `extra`
//! - AC-01.f: an unknown provider kind does not deserialize
//!
//! Agent mode:
//! - `AiAsk` without `conversation_id`/`agent` reads `None`/`false`; both round-trip
//! - `AiPreview` without `conversation_id`/`round`/`appended_text` reads `None`/`0`/`""`
//! - `AiEvent` `tool_call`, `tool_result`, `awaiting_continue` tag `type`
//! - `AiToolOutcome` snake_case; `AI_CLIENT` is `Sendrook Assistant`

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::*;
use crate::{
    AssertOp, AssertTarget, Assertion, Diagnostic, ErrorInfo, SecretScope, TestResult, TestSource,
    UserSettings,
};

const PROVIDERS: [(AiProvider, &str); 4] = [
    (AiProvider::Gateway, "gateway"),
    (AiProvider::Anthropic, "anthropic"),
    (AiProvider::OpenAi, "openai"),
    (AiProvider::Ollama, "ollama"),
];

fn settings(value: Value) -> UserSettings {
    serde_json::from_value(value).unwrap()
}

fn written(settings: &UserSettings) -> Value {
    serde_json::to_value(settings).unwrap()
}

fn round_trip<T>(value: &T, expected: &Value)
where
    T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_value(value).unwrap();
    assert_eq!(&json, expected);
    let back: T = serde_json::from_value(json).unwrap();
    assert_eq!(&back, value);
}

// ---- AC-01.a ----

#[test]
fn ac01_a_provider_kinds_serialize_to_their_names_and_as_str_matches() {
    for (provider, name) in PROVIDERS {
        round_trip(&provider, &json!(name));
        assert_eq!(provider.as_str(), name);
    }
}

#[test]
fn ac01_a_auth_schemes_serialize_to_their_names_and_default_to_bearer() {
    round_trip(&AiAuthScheme::Bearer, &json!("bearer"));
    round_trip(&AiAuthScheme::XApiKey, &json!("x_api_key"));
    assert_eq!(AiAuthScheme::default(), AiAuthScheme::Bearer);
}

#[test]
fn ac01_a_only_ollama_needs_no_key() {
    for (provider, name) in PROVIDERS {
        assert_eq!(provider.needs_key(), name != "ollama", "{name}");
    }
}

// ---- AC-01.b ----

#[test]
fn ac01_b_settings_without_ai_read_the_default_and_write_no_ai_key() {
    for old in [json!({}), json!({"language": "vi", "editor_font_size": 14})] {
        let read = settings(old.clone());
        assert_eq!(read.ai, AiSettings::default(), "{old}");
        assert!(written(&read).get("ai").is_none(), "{old}");
    }
    assert!(written(&UserSettings::default()).get("ai").is_none());
}

#[test]
fn ac01_b_default_ai_settings_are_off_with_a_60_second_idle_and_empty_kinds() {
    let ai = AiSettings::default();
    assert_eq!(ai.provider, None);
    assert_eq!(ai.stream_idle_timeout_sec, 60);
    assert_eq!(ai.gateway, AiGateway::default());
    assert!(ai.gateway.base_url.is_empty());
    assert!(ai.gateway.custom_headers.is_empty());
    assert!(ai.gateway.models.is_empty());
    for kind in [&ai.anthropic, &ai.openai, &ai.ollama] {
        assert_eq!(kind, &AiEndpoint::default());
        assert_eq!(kind.base_url, None);
        assert!(kind.models.is_empty());
    }
    assert!(ai.extra.is_empty());
    assert!(ai.is_default());
}

#[test]
fn ac01_b_choosing_ollama_writes_only_the_provider() {
    let mut s = UserSettings::default();
    s.ai.provider = Some(AiProvider::Ollama);
    assert!(!s.ai.is_default());
    let json = written(&s);
    assert_eq!(json["ai"], json!({"provider": "ollama"}));
    assert_eq!(settings(json).ai, s.ai);
}

// ---- AC-01.c ----

#[test]
fn ac01_c_ai_secret_scope_is_tagged_ai_with_its_provider() {
    round_trip(
        &SecretScope::Ai {
            provider: AiProvider::Gateway,
        },
        &json!({"type": "ai", "provider": "gateway"}),
    );
    for (provider, name) in PROVIDERS {
        round_trip(
            &SecretScope::Ai { provider },
            &json!({"type": "ai", "provider": name}),
        );
    }
}

// ---- AC-01.d ----

fn result() -> AiResult {
    AiResult {
        text: "a".into(),
        segments: vec![AiSegment::Text { text: "a".into() }],
        warnings: vec![],
    }
}

fn artifact() -> AiArtifact {
    let assertions = vec![Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: crate::Extra::new(),
    }];
    AiArtifact {
        kind: AiArtifactKind::Assertions,
        raw: "[]".into(),
        copy_text: "[]".into(),
        request: None,
        assertions,
        results: vec![Some(TestResult {
            name: "Status == 200".into(),
            passed: true,
            error: None,
            source: TestSource::Assertion,
            owner: "request".into(),
            elapsed_us: 0,
            reason: None,
        })],
        script: None,
        problems: vec![Diagnostic::new("ai.invalid_output", "x")],
    }
}

#[test]
fn ac17_a_results_keep_a_null_for_a_row_not_evaluated_and_read_old_results() {
    let mut a = artifact();
    a.results.push(None);
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(json["results"][1], Value::Null);
    let back: AiArtifact = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back.results, a.results);
    let mut old = json;
    old["results"] = json!([serde_json::to_value(a.results[0].as_ref().unwrap()).unwrap()]);
    let read: AiArtifact = serde_json::from_value(old).unwrap();
    assert_eq!(read.results, artifact().results);
}

#[test]
fn ac01_d_delta_event_is_tagged_delta_with_its_text() {
    round_trip(
        &AiEvent::Delta { text: "a".into() },
        &json!({"type": "delta", "text": "a"}),
    );
}

#[test]
fn ac01_d_done_failed_and_cancelled_events_are_tagged_by_name() {
    let error = ErrorInfo {
        code: "ai.key_invalid".into(),
        message: "The provider rejected the API key.".into(),
        detail: BTreeMap::new(),
    };
    let events = [
        (
            AiEvent::Done { result: result() },
            json!({"type": "done", "result": serde_json::to_value(result()).unwrap()}),
        ),
        (
            AiEvent::Failed {
                error: error.clone(),
            },
            json!({"type": "failed", "error": serde_json::to_value(&error).unwrap()}),
        ),
        (
            AiEvent::Cancelled { text: "Hel".into() },
            json!({"type": "cancelled", "text": "Hel"}),
        ),
    ];
    for (event, expected) in events {
        round_trip(&event, &expected);
    }
}

#[test]
fn ac01_d_segments_are_tagged_text_code_and_artifact() {
    round_trip(
        &AiSegment::Text { text: "t".into() },
        &json!({"type": "text", "text": "t"}),
    );
    round_trip(
        &AiSegment::Code {
            lang: "js".into(),
            text: "1".into(),
        },
        &json!({"type": "code", "lang": "js", "text": "1"}),
    );
    // The artifact's own fields next to the tag.
    let mut json = serde_json::to_value(artifact()).unwrap();
    json["type"] = json!("artifact");
    assert_eq!(json["kind"], "assertions");
    let segment: AiSegment = serde_json::from_value(json.clone()).unwrap();
    assert!(
        matches!(&segment, AiSegment::Artifact(a) if a.kind == AiArtifactKind::Assertions
            && a.assertions == artifact().assertions),
        "{segment:?}"
    );
    assert_eq!(serde_json::to_value(&segment).unwrap(), json);
}

#[test]
fn ac01_d_artifact_kinds_are_snake_case() {
    round_trip(&AiArtifactKind::Request, &json!("request"));
    round_trip(&AiArtifactKind::Assertions, &json!("assertions"));
    round_trip(&AiArtifactKind::Test, &json!("test"));
}

// ---- AC-01.e ----

#[test]
fn ac01_e_gateway_settings_round_trip_with_default_scheme_and_unknown_keys() {
    let input = json!({"ai": {
        "provider": "gateway",
        "gateway": {
            "base_url": "https://gw.example",
            "custom_headers": {"X-Tenant": "t1"},
            "models": ["m-1"],
            "x": 1
        },
        "x": 1
    }});
    let read = settings(input);
    let ai = &read.ai;
    assert_eq!(ai.provider, Some(AiProvider::Gateway));
    assert_eq!(ai.gateway.base_url, "https://gw.example");
    assert_eq!(ai.gateway.auth_scheme, AiAuthScheme::Bearer);
    assert_eq!(
        ai.gateway.custom_headers,
        BTreeMap::from([("X-Tenant".to_owned(), "t1".to_owned())])
    );
    assert_eq!(ai.gateway.models, ["m-1"]);
    assert_eq!(ai.gateway.extra.get("x"), Some(&json!(1)));
    assert_eq!(ai.extra.get("x"), Some(&json!(1)));
    let json = written(&read);
    assert_eq!(
        json["ai"],
        json!({
            "provider": "gateway",
            "gateway": {
                "base_url": "https://gw.example",
                "auth_scheme": "bearer",
                "custom_headers": {"X-Tenant": "t1"},
                "models": ["m-1"],
                "x": 1
            },
            "x": 1
        })
    );
    assert_eq!(settings(json).ai, read.ai);
}

#[test]
fn ac01_e_custom_headers_are_written_in_sorted_key_order() {
    let gateway = AiGateway {
        base_url: "https://gw.example".into(),
        auth_scheme: AiAuthScheme::XApiKey,
        custom_headers: BTreeMap::from([
            ("X-Tenant".to_owned(), "t1".to_owned()),
            ("A-Route".to_owned(), "eu".to_owned()),
        ]),
        models: vec!["m-1".into()],
        extra: crate::Extra::new(),
    };
    let text = serde_json::to_string(&gateway).unwrap();
    let route = text.find("A-Route").unwrap();
    let tenant = text.find("X-Tenant").unwrap();
    assert!(route < tenant, "{text}");
    assert!(text.contains(r#""auth_scheme":"x_api_key""#), "{text}");
    let back: AiGateway = serde_json::from_str(&text).unwrap();
    assert_eq!(back, gateway);
}

// ---- AC-01.f ----

#[test]
fn ac01_f_an_unknown_provider_kind_is_a_deserialize_error() {
    let err = serde_json::from_value::<UserSettings>(json!({"ai": {"provider": "bedrock"}}));
    assert!(err.is_err(), "{err:?}");
    assert!(serde_json::from_value::<AiProvider>(json!("bedrock")).is_err());
}

// ---- agent mode: conversation fields, tool events, tool outcomes ----

fn ask() -> AiAsk {
    AiAsk {
        request_id: None,
        snapshot_id: None,
        include_body: false,
        include_error: false,
        question: "Q1".into(),
        locale: "en".into(),
        conversation_id: Some("0123456789abcdef0123456789abcdef".into()),
        agent: true,
    }
}

fn preview() -> AiPreview {
    AiPreview {
        preview_id: "p1".into(),
        provider: AiProvider::Anthropic,
        model: "m".into(),
        endpoint: "https://api.example/v1/messages".into(),
        headers: vec![("x-api-key".into(), "***".into())],
        context_text: "ctx".into(),
        body_text: "{}".into(),
        masked_count: 1,
        bytes: 2,
        conversation_id: Some("0123456789abcdef0123456789abcdef".into()),
        round: 3,
        appended_text: "list_collections: {}".into(),
    }
}

/// `value` serialized, without the keys `drop`.
fn without<T: Serialize>(value: &T, drop: &[&str]) -> Value {
    let mut json = serde_json::to_value(value).unwrap();
    let object = json.as_object_mut().unwrap();
    for key in drop {
        assert!(object.remove(*key).is_some(), "{key} is written");
    }
    json
}

#[test]
fn ac01_a_ask_without_conversation_and_agent_reads_none_and_false() {
    let read: AiAsk =
        serde_json::from_value(without(&ask(), &["conversation_id", "agent"])).unwrap();
    assert_eq!(read.conversation_id, None);
    assert!(!read.agent);
    assert_eq!(read.question, "Q1");
}

#[test]
fn ac01_a_ask_with_conversation_and_agent_round_trips() {
    let json = serde_json::to_value(ask()).unwrap();
    assert_eq!(
        json["conversation_id"],
        json!("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(json["agent"], json!(true));
    let back: AiAsk = serde_json::from_value(json).unwrap();
    assert_eq!(back, ask());
}

#[test]
fn ac01_b_preview_without_agent_fields_reads_none_zero_and_empty() {
    let read: AiPreview = serde_json::from_value(without(
        &preview(),
        &["conversation_id", "round", "appended_text"],
    ))
    .unwrap();
    assert_eq!(read.conversation_id, None);
    assert_eq!(read.round, 0);
    assert_eq!(read.appended_text, "");
    assert_eq!(read.body_text, "{}");
}

#[test]
fn ac01_b_preview_with_agent_fields_round_trips() {
    let json = serde_json::to_value(preview()).unwrap();
    assert_eq!(
        json["conversation_id"],
        json!("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(json["round"], json!(3));
    assert_eq!(json["appended_text"], json!("list_collections: {}"));
    let back: AiPreview = serde_json::from_value(json).unwrap();
    assert_eq!(back, preview());
}

#[test]
fn ac01_c_tool_call_event_is_tagged_tool_call() {
    round_trip(
        &AiEvent::ToolCall {
            call_id: "c1".into(),
            tool: "get_request".into(),
            args: "{}".into(),
        },
        &json!({"type": "tool_call", "call_id": "c1", "tool": "get_request", "args": "{}"}),
    );
}

#[test]
fn ac01_c_tool_result_event_is_tagged_tool_result() {
    round_trip(
        &AiEvent::ToolResult {
            call_id: "c3".into(),
            tool: "send_request".into(),
            outcome: AiToolOutcome::Denied,
            code: Some("mcp_server.permission_denied".into()),
            status: None,
            detail: "denied by the user".into(),
        },
        &json!({
            "type": "tool_result",
            "call_id": "c3",
            "tool": "send_request",
            "outcome": "denied",
            "code": "mcp_server.permission_denied",
            "status": null,
            "detail": "denied by the user"
        }),
    );
}

#[test]
fn ac01_c_tool_result_event_keeps_an_ok_status() {
    round_trip(
        &AiEvent::ToolResult {
            call_id: "c4".into(),
            tool: "send_request".into(),
            outcome: AiToolOutcome::Ok,
            code: None,
            status: Some(200),
            detail: "{\"status\":200}".into(),
        },
        &json!({
            "type": "tool_result",
            "call_id": "c4",
            "tool": "send_request",
            "outcome": "ok",
            "code": null,
            "status": 200,
            "detail": "{\"status\":200}"
        }),
    );
}

#[test]
fn ac01_c_awaiting_continue_event_carries_the_next_preview() {
    round_trip(
        &AiEvent::AwaitingContinue { next: preview() },
        &json!({
            "type": "awaiting_continue",
            "next": serde_json::to_value(preview()).unwrap()
        }),
    );
}

#[test]
#[allow(clippy::needless_borrows_for_generic_args)]
fn ac01_d_tool_outcomes_are_snake_case() {
    for (outcome, text) in [
        (AiToolOutcome::Ok, "ok"),
        (AiToolOutcome::Error, "error"),
        (AiToolOutcome::Denied, "denied"),
        (AiToolOutcome::Timeout, "timeout"),
        (AiToolOutcome::Cancelled, "cancelled"),
    ] {
        round_trip(&outcome, &json!(text));
    }
}

#[test]
fn ac01_e_the_assistant_client_name_is_sendrook_assistant() {
    assert_eq!(crate::AI_CLIENT, "Sendrook Assistant");
}
