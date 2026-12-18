//! Assistant agent codes, a module of the existing `i18n_codes` binary:
//! `ERROR_CODES` / `WARNING_CODES` membership, `EngineError::Ai*` code and args of the
//! agent mode, the `errors.ftl` sentences in en and vi, and the in-app client name of
//! `assistant.ftl`.
//!
//! Checks:
//! - the seven agent codes are in `ERROR_CODES` once and never in `WARNING_CODES`
//! - every variant answers its code and exactly its args (numbers as decimal text)
//! - en key = the contract sentence; vi has the key, differs from en; no em dash
//! - `assistant-agent-client` = `Sendrook Assistant` in en, translated in vi

use std::collections::BTreeSet;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::{errors_ftl, sentence, variables};

/// Agent error codes, their arguments and the exact English sentence.
const AGENT_CODES: &[(&str, &[&str], &str)] = &[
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

/// A variant with sample fields, its code and the args it must answer.
type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);

/// Every agent variant of `EngineError` with sample fields.
fn agent_errors() -> Vec<Case> {
    use sendrook_engine::EngineError as E;
    vec![
        (E::AiToolsUnavailable, "ai.tools_unavailable", vec![]),
        (
            E::AiToolsUnsupported {
                model: "llama3".into(),
            },
            "ai.tools_unsupported",
            vec![("model", "llama3")],
        ),
        (
            E::AiAgentRoundLimit { max: 8 },
            "ai.agent_round_limit",
            vec![("max", "8")],
        ),
        (
            E::AiConversationTooLong { limit: 524_288 },
            "ai.conversation_too_long",
            vec![("limit", "524288")],
        ),
        (E::AiConversationMissing, "ai.conversation_missing", vec![]),
        (
            E::AiToolArgsTooLong { limit: 65_536 },
            "ai.tool_args_too_long",
            vec![("limit", "65536")],
        ),
        (
            E::AiToolCallsLimit { max: 4 },
            "ai.tool_calls_limit",
            vec![("max", "4")],
        ),
    ]
}

fn stated(code: &str) -> &'static [&'static str] {
    AGENT_CODES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, names, _)| *names)
        .unwrap_or_else(|| panic!("unexpected code {code}"))
}

// ---- every code registered once, as an error ----

#[test]
fn ac02_a_agent_codes_are_listed_once_as_errors() {
    for (code, _, _) in AGENT_CODES {
        let times = ERROR_CODES.iter().filter(|c| *c == code).count();
        assert_eq!(times, 1, "ERROR_CODES lists {code} {times} times");
    }
}

#[test]
fn ac02_c_no_agent_code_is_a_warning() {
    for (code, _, _) in AGENT_CODES {
        assert!(!WARNING_CODES.contains(code), "{code} is a warning");
    }
}

// ---- every variant's code and args ----

#[test]
fn ac02_a_every_agent_variant_has_its_code_and_args() {
    let mut seen = BTreeSet::new();
    for (error, code, expected) in agent_errors() {
        assert_eq!(error.code(), code);
        assert!(seen.insert(code), "{code} returned twice");
        let args = error.args();
        assert_eq!(
            args.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            stated(code).iter().copied().collect::<BTreeSet<_>>(),
            "{code} args"
        );
        for (key, value) in expected {
            assert_eq!(
                args.get(key).map(String::as_str),
                Some(value),
                "{code} {key}: {args:?}"
            );
        }
    }
    assert_eq!(seen.len(), AGENT_CODES.len());
}

#[test]
fn ac02_a_round_limit_answers_its_max_as_text() {
    let error = EngineError::AiAgentRoundLimit { max: 8 };
    assert_eq!(error.code(), "ai.agent_round_limit");
    let args = error.args();
    assert_eq!(args.len(), 1, "{args:?}");
    assert_eq!(args.get("max").map(String::as_str), Some("8"));
}

// ---- the `errors.ftl` sentences in en and vi ----

#[test]
fn ac02_b_agent_keys_have_the_contract_sentence_in_en_and_a_translation_in_vi() {
    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in AGENT_CODES {
        let used: BTreeSet<&str> = names.iter().copied().collect();
        let line = sentence(&en, code);
        assert_eq!(line, *english, "en {code}");
        assert_eq!(variables(line), used, "en {code} variables");
        assert!(!line.contains('—'), "en {code} has em dash: {line}");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        assert!(!local.contains('—'), "vi {code} has em dash: {local}");
        assert_eq!(variables(local), used, "vi {code} variables");
    }
}

// ---- the in-app client name ----

/// The value of message `key` in `locales/<lang>/assistant.ftl`; empty when absent.
fn assistant_value(lang: &str, key: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("assistant.ftl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .find_map(|line| {
            line.split_once('=')
                .filter(|(id, _)| id.trim() == key)
                .map(|(_, value)| value.trim().to_owned())
        })
        .unwrap_or_default()
}

#[test]
fn ac36_a_agent_client_name_is_in_en_and_translated_in_vi() {
    let en = assistant_value("en", "assistant-agent-client");
    assert_eq!(en, "Sendrook Assistant");
    let vi = assistant_value("vi", "assistant-agent-client");
    assert!(!vi.is_empty(), "vi assistant-agent-client is missing");
    assert_ne!(vi, en, "vi assistant-agent-client is the English name");
    assert!(!vi.contains('—'), "vi has em dash: {vi}");
}
