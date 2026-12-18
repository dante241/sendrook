//! The agent model types on the wire and the agent error codes: JSON defaults and
//! round trips, `ERROR_CODES`, `code()`/`args()`, `errors.ftl` sentences.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};
use sendrook_model::{AI_CLIENT, AiAsk, AiEvent, AiPreview, AiToolOutcome, McpActivity, McpAsk};
use serde_json::{Value, json};

use super::support::{CLIENT, args};

/// The codes with their args and English sentence.
const ERRORS: &[(&str, &[&str], &str)] = &[
    (
        "ai.tools_unavailable",
        &[],
        "Agent mode is not available here.",
    ),
    (
        "ai.tools_unsupported",
        &["model"],
        "The model { $model } does not accept tools. Turn Agent off or choose another model.",
    ),
    (
        "ai.agent_round_limit",
        &["max"],
        "The assistant stopped after { $max } steps. Ask again to continue.",
    ),
    (
        "ai.conversation_too_long",
        &["limit"],
        "This conversation is too long to send (over { $limit } bytes). Start a new conversation.",
    ),
    (
        "ai.conversation_missing",
        &[],
        "This conversation has ended. Start a new conversation.",
    ),
    (
        "ai.tool_args_too_long",
        &["limit"],
        "The model sent tool input over { $limit } bytes; nothing was run.",
    ),
    (
        "ai.tool_calls_limit",
        &["max"],
        "The model asked for more than { $max } tools at once; the rest were skipped.",
    ),
];

fn round_trip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    serde_json::from_value(serde_json::to_value(value).unwrap()).unwrap()
}

fn preview_json() -> Value {
    json!({
        "preview_id": "pv-1", "provider": "anthropic", "model": "m1",
        "endpoint": "https://api.anthropic.com/v1/messages",
        "headers": [["x-api-key", "***"]], "context_text": "", "body_text": "{}",
        "masked_count": 0, "bytes": 2
    })
}

#[test]
fn ac01_a_ask_without_agent_fields_reads_defaults_and_round_trips() {
    let base = json!({
        "request_id": null, "snapshot_id": null, "include_body": false,
        "include_error": false, "question": "hi", "locale": "en"
    });
    let ask: AiAsk = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(ask.conversation_id, None);
    assert!(!ask.agent);
    let mut full = base;
    full["conversation_id"] = json!("0123456789abcdef0123456789abcdef");
    full["agent"] = json!(true);
    let ask: AiAsk = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(
        ask.conversation_id.as_deref(),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert!(ask.agent);
    assert_eq!(serde_json::to_value(&ask).unwrap(), full);
    assert_eq!(round_trip(&ask), ask);
}

#[test]
fn ac01_b_preview_without_agent_fields_reads_defaults_and_round_trips() {
    let p: AiPreview = serde_json::from_value(preview_json()).unwrap();
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
    assert_eq!(p.appended_text, "");
    let mut full = preview_json();
    full["conversation_id"] = json!("0123456789abcdef0123456789abcdef");
    full["round"] = json!(2);
    full["appended_text"] = json!("list_collections: {}");
    let p: AiPreview = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(p.round, 2);
    assert_eq!(p.appended_text, "list_collections: {}");
    assert_eq!(serde_json::to_value(&p).unwrap(), full);
    assert_eq!(round_trip(&p), p);
}

#[test]
fn ac01_c_tool_events_have_their_json_shape() {
    let call = AiEvent::ToolCall {
        call_id: "c1".into(),
        tool: "get_request".into(),
        args: "{}".into(),
    };
    let want = json!({"type": "tool_call", "call_id": "c1", "tool": "get_request", "args": "{}"});
    assert_eq!(serde_json::to_value(&call).unwrap(), want);
    assert_eq!(serde_json::from_value::<AiEvent>(want).unwrap(), call);

    let result = json!({
        "type": "tool_result", "call_id": "c3", "tool": "send_request", "outcome": "denied",
        "code": "mcp_server.permission_denied", "status": null, "detail": "…"
    });
    let event: AiEvent = serde_json::from_value(result.clone()).unwrap();
    assert_eq!(
        event,
        AiEvent::ToolResult {
            call_id: "c3".into(),
            tool: "send_request".into(),
            outcome: AiToolOutcome::Denied,
            code: Some("mcp_server.permission_denied".into()),
            status: None,
            detail: "…".into(),
        }
    );
    assert_eq!(serde_json::to_value(&event).unwrap(), result);

    let next: AiPreview = serde_json::from_value(preview_json()).unwrap();
    let awaiting = AiEvent::AwaitingContinue { next: next.clone() };
    let got = serde_json::to_value(&awaiting).unwrap();
    assert_eq!(got["type"], "awaiting_continue");
    assert_eq!(got["next"], serde_json::to_value(&next).unwrap());
    assert_eq!(serde_json::from_value::<AiEvent>(got).unwrap(), awaiting);
}

#[test]
fn ac01_d_tool_outcomes_are_snake_case() {
    for (o, name) in [
        (AiToolOutcome::Ok, "ok"),
        (AiToolOutcome::Error, "error"),
        (AiToolOutcome::Denied, "denied"),
        (AiToolOutcome::Timeout, "timeout"),
        (AiToolOutcome::Cancelled, "cancelled"),
    ] {
        assert_eq!(serde_json::to_value(o).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<AiToolOutcome>(json!(name)).unwrap(),
            o
        );
    }
}

#[test]
fn ac01_e_ai_client_is_sendrook_assistant() {
    assert_eq!(AI_CLIENT, "Sendrook Assistant");
    assert_eq!(AI_CLIENT, CLIENT);
}

#[test]
fn ac01_f_mcp_ask_and_activity_in_app_defaults_false_and_round_trips() {
    let ask = json!({
        "id": "a1", "client": "probe", "workspace": "/w", "request_name": "Login",
        "method": "POST", "kind": "http", "environment": null, "snippet": "POST /",
        "unsaved": false
    });
    let got: McpAsk = serde_json::from_value(ask.clone()).unwrap();
    assert!(!got.in_app);
    let mut on = ask;
    on["in_app"] = json!(true);
    let got: McpAsk = serde_json::from_value(on.clone()).unwrap();
    assert!(got.in_app);
    assert_eq!(serde_json::to_value(&got).unwrap(), on);

    let activity = json!({
        "seq": 1, "at_ms": 5, "client": "probe", "tool": "send_request", "workspace": "/w",
        "request": "Login", "outcome": "ok", "code": null, "status": 200, "elapsed_ms": 3
    });
    let got: McpActivity = serde_json::from_value(activity.clone()).unwrap();
    assert!(!got.in_app);
    let mut on = activity;
    on["in_app"] = json!(true);
    let got: McpActivity = serde_json::from_value(on.clone()).unwrap();
    assert!(got.in_app);
    assert_eq!(serde_json::to_value(&got).unwrap(), on);
}

#[test]
fn ac02_a_codes_are_registered_with_their_args() {
    for (code, _, _) in ERRORS {
        let n = ERROR_CODES.iter().filter(|c| *c == code).count();
        assert_eq!(n, 1, "{code} in ERROR_CODES {n} times");
    }
    let s = String::from;
    type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (
            EngineError::AiToolsUnavailable,
            "ai.tools_unavailable",
            vec![],
        ),
        (
            EngineError::AiToolsUnsupported { model: s("m1") },
            "ai.tools_unsupported",
            vec![("model", "m1")],
        ),
        (
            EngineError::AiAgentRoundLimit { max: 8 },
            "ai.agent_round_limit",
            vec![("max", "8")],
        ),
        (
            EngineError::AiConversationTooLong { limit: 524_288 },
            "ai.conversation_too_long",
            vec![("limit", "524288")],
        ),
        (
            EngineError::AiConversationMissing,
            "ai.conversation_missing",
            vec![],
        ),
        (
            EngineError::AiToolArgsTooLong { limit: 65_536 },
            "ai.tool_args_too_long",
            vec![("limit", "65536")],
        ),
        (
            EngineError::AiToolCallsLimit { max: 4 },
            "ai.tool_calls_limit",
            vec![("max", "4")],
        ),
    ];
    assert_eq!(cases.len(), ERRORS.len());
    for (e, code, want) in cases {
        assert_eq!(e.code(), code);
        assert_eq!(e.args(), args(&want), "{code}");
        let names: Vec<&str> = (ERRORS.iter())
            .find(|(c, _, _)| *c == code)
            .map(|(_, a, _)| a.to_vec())
            .unwrap();
        assert_eq!(
            e.args().keys().map(String::as_str).collect::<Vec<_>>(),
            names
        );
    }
}

fn ftl(lang: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `id → value` of every message of a Fluent file, continuation lines joined by one
/// space.
fn messages(text: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut last: Option<String> = None;
    for line in text.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(v) = last.as_ref().and_then(|k| out.get_mut(k)) {
                let part = line.trim();
                if !part.is_empty() {
                    v.push(' ');
                    v.push_str(part);
                }
            }
            continue;
        }
        last = None;
        if line.starts_with(['#', '.']) {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_owned();
            out.insert(key.clone(), v.trim().to_owned());
            last = Some(key);
        }
    }
    out
}

#[test]
fn ac02_b_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one() {
    let (en, vi) = (messages(&ftl("en")), messages(&ftl("vi")));
    for (code, _, sentence) in ERRORS {
        let key = code.replace('.', "-");
        let e = en.get(&key).unwrap_or_else(|| panic!("en lacks {key}"));
        let v = vi.get(&key).unwrap_or_else(|| panic!("vi lacks {key}"));
        assert_eq!(e, sentence, "en {key}");
        assert_ne!(v, e, "vi {key} is the English text");
        for text in [e, v] {
            assert!(!text.contains('—'), "{key} holds an em dash: {text}");
        }
    }
}

#[test]
fn ac02_c_no_agent_code_is_a_warning() {
    for (code, _, _) in ERRORS {
        assert!(!WARNING_CODES.contains(code), "{code} is a warning");
    }
}
