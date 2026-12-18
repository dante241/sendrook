//! The assistant codes: registered in `ERROR_CODES` / `WARNING_CODES` (never both),
//! every `EngineError::Ai*` variant with its `code()` and args, and `errors.ftl` keys
//! `ai-<kind>` with the English sentence of the contract and a different Vietnamese
//! text, no `—`.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-02.a | `ac02_a_codes_are_registered_once` |
//! | AC-02.b | `ac02_b_engine_error_variants_have_code_and_args` |
//! | AC-02.c | `ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one` |

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::support::args;

/// › Mã: errors with their args and English sentence (`ai.rate_limited` is a select).
const ERRORS: &[(&str, &[&str], &str)] = &[
    (
        "ai.disabled",
        &[],
        "The assistant is off. Choose a provider in Settings.",
    ),
    (
        "ai.key_missing",
        &["provider"],
        "No API key is saved for { $provider }.",
    ),
    (
        "ai.model_missing",
        &["provider"],
        "Enter a model name for { $provider } in Settings.",
    ),
    ("ai.question_empty", &[], "Type a question first."),
    (
        "ai.endpoint_missing",
        &["provider"],
        "Enter a base URL for { $provider } in Settings.",
    ),
    (
        "ai.header_invalid",
        &["name"],
        "The header { $name } cannot be a custom header; credentials go in the API key field.",
    ),
    (
        "ai.timeout_invalid",
        &["secs"],
        "The idle timeout must be between 1 and 3600 seconds, not { $secs }.",
    ),
    (
        "ai.endpoint_invalid",
        &["url"],
        "The base URL { $url } is not valid.",
    ),
    (
        "ai.endpoint_insecure",
        &["url"],
        "An API key is only sent over HTTPS; { $url } uses plain HTTP.",
    ),
    ("ai.key_invalid", &[], "The provider rejected the API key."),
    (
        "ai.model_not_found",
        &["model"],
        "The provider has no model named { $model }.",
    ),
    (
        "ai.rate_limited",
        &["retry_after"],
        "{ $retry_after -> [0] The provider is rate limiting requests. Try again later. *[other] The provider is rate limiting requests. Try again in { $retry_after } s. }",
    ),
    (
        "ai.provider_error",
        &["status", "message"],
        "The provider answered { $status }: { $message }",
    ),
    (
        "ai.unreachable",
        &["endpoint", "cause"],
        "Could not reach { $endpoint } ({ $cause }).",
    ),
    (
        "ai.timeout",
        &["phase", "secs"],
        "The provider did not answer in time ({ $phase }, { $secs } s).",
    ),
    (
        "ai.preview_expired",
        &[],
        "This preview is out of date. Review it again.",
    ),
    (
        "ai.busy",
        &[],
        "The assistant is already answering in this window.",
    ),
];

/// › Mã: warnings.
const WARNINGS: &[(&str, &[&str], &str)] = &[
    (
        "ai.invalid_output",
        &["kind", "reason"],
        "The suggested { $kind } could not be used ({ $reason }).",
    ),
    (
        "ai.reply_truncated",
        &[],
        "The reply was cut at the size limit.",
    ),
    (
        "ai.models_unavailable",
        &["provider", "cause"],
        "Could not list models from { $provider } ({ $cause }). You can still type model names.",
    ),
];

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
fn ac02_a_codes_are_registered_once() {
    for (code, _, _) in ERRORS {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
        assert!(!WARNING_CODES.contains(code), "{code} is also a warning");
    }
    for (code, _, _) in WARNINGS {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
        assert!(!ERROR_CODES.contains(code), "{code} is also in ERROR_CODES");
    }
    let ai = |codes: &[&str]| codes.iter().filter(|c| c.starts_with("ai.")).count();
    // Seven agent-mode `ai.*` error codes came later and are checked with the agent.
    assert_eq!(ai(ERROR_CODES), ERRORS.len() + 7, "ai.* in ERROR_CODES");
    assert_eq!(ai(WARNING_CODES), WARNINGS.len(), "ai.* in WARNING_CODES");
}

#[test]
fn ac02_b_engine_error_variants_have_code_and_args() {
    let s = String::from;
    type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);
    let cases: Vec<Case> = vec![
        (EngineError::AiDisabled, "ai.disabled", vec![]),
        (
            EngineError::AiKeyMissing {
                provider: s("anthropic"),
            },
            "ai.key_missing",
            vec![("provider", "anthropic")],
        ),
        (
            EngineError::AiModelMissing {
                provider: s("anthropic"),
            },
            "ai.model_missing",
            vec![("provider", "anthropic")],
        ),
        (EngineError::AiQuestionEmpty, "ai.question_empty", vec![]),
        (
            EngineError::AiEndpointMissing {
                provider: s("gateway"),
            },
            "ai.endpoint_missing",
            vec![("provider", "gateway")],
        ),
        (
            EngineError::AiHeaderInvalid {
                name: s("Authorization"),
            },
            "ai.header_invalid",
            vec![("name", "Authorization")],
        ),
        (
            EngineError::AiTimeoutInvalid { secs: s("0") },
            "ai.timeout_invalid",
            vec![("secs", "0")],
        ),
        (
            EngineError::AiEndpointInvalid {
                url: s("ht!tp://x"),
            },
            "ai.endpoint_invalid",
            vec![("url", "ht!tp://x")],
        ),
        (
            EngineError::AiEndpointInsecure {
                url: s("http://api.example.test"),
            },
            "ai.endpoint_insecure",
            vec![("url", "http://api.example.test")],
        ),
        (EngineError::AiKeyInvalid, "ai.key_invalid", vec![]),
        (
            EngineError::AiModelNotFound { model: s("m-9") },
            "ai.model_not_found",
            vec![("model", "m-9")],
        ),
        (
            EngineError::AiRateLimited {
                retry_after: s("7"),
            },
            "ai.rate_limited",
            vec![("retry_after", "7")],
        ),
        (
            EngineError::AiProviderError {
                status: s("500"),
                message: s("boom ***"),
            },
            "ai.provider_error",
            vec![("status", "500"), ("message", "boom ***")],
        ),
        (
            EngineError::AiUnreachable {
                endpoint: s("http://127.0.0.1:9/v1/messages"),
                cause: s("http.connect"),
            },
            "ai.unreachable",
            vec![
                ("endpoint", "http://127.0.0.1:9/v1/messages"),
                ("cause", "http.connect"),
            ],
        ),
        (
            EngineError::AiTimeout {
                phase: s("head"),
                secs: s("1"),
            },
            "ai.timeout",
            vec![("phase", "head"), ("secs", "1")],
        ),
        (EngineError::AiPreviewExpired, "ai.preview_expired", vec![]),
        (EngineError::AiBusy, "ai.busy", vec![]),
        (
            EngineError::AiInvalidOutput {
                kind: s("request"),
                reason: s("curl"),
            },
            "ai.invalid_output",
            vec![("kind", "request"), ("reason", "curl")],
        ),
        (
            EngineError::AiModelsUnavailable {
                provider: s("gateway"),
                cause: s("ai.key_missing"),
            },
            "ai.models_unavailable",
            vec![("provider", "gateway"), ("cause", "ai.key_missing")],
        ),
    ];
    for (e, code, pairs) in cases {
        assert_eq!(e.code(), code, "{e:?}");
        assert_eq!(e.args(), args(&pairs), "{code}");
    }
}

#[test]
fn ac02_c_errors_ftl_has_the_english_sentence_and_a_different_vietnamese_one() {
    let en = messages(&ftl("en"));
    let vi = messages(&ftl("vi"));
    for (code, names, sentence) in ERRORS.iter().chain(WARNINGS) {
        let key = code.replace('.', "-");
        let e = en
            .get(&key)
            .unwrap_or_else(|| panic!("en/errors.ftl lacks {key}"));
        assert_eq!(e, sentence, "en {key}");
        let v = vi
            .get(&key)
            .unwrap_or_else(|| panic!("vi/errors.ftl lacks {key}"));
        assert_ne!(v, e, "vi {key} equals en");
        assert!(!e.contains('—') && !v.contains('—'), "{key} has an em dash");
        for name in names.iter() {
            assert!(
                v.contains(&format!("${name}")),
                "vi {key} never uses ${name}: {v}"
            );
        }
    }
}
