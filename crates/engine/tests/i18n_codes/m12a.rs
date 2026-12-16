//! M12A assistant codes: `ERROR_CODES` / `WARNING_CODES` membership (AC-02.a),
//! `EngineError::Ai*` code and args (AC-02.b), and the `errors.ftl` sentences in en
//! and vi (AC-02.c).

use std::collections::BTreeSet;

use sendrook_engine::{ERROR_CODES, EngineError, WARNING_CODES};

use super::{errors_ftl, sentence, variables};

/// Assistant error codes, their arguments and the exact English sentence.
const AI_ERROR_CODES: &[(&str, &[&str], &str)] = &[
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

/// `ai.rate_limited` selects on `retry_after`: `[0]` and `*[other]` sentences.
const RATE_LIMITED: (&str, &str) = (
    "The provider is rate limiting requests. Try again later.",
    "The provider is rate limiting requests. Try again in { $retry_after } s.",
);

/// Assistant warning codes, their arguments and the exact English sentence.
const AI_WARNING_CODES: &[(&str, &[&str], &str)] = &[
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

/// A variant with sample fields, its code and the args it must answer.
type Case = (EngineError, &'static str, Vec<(&'static str, &'static str)>);

/// Every `EngineError::Ai*` variant with sample fields, its code and the args it must answer.
fn ai_errors() -> Vec<Case> {
    use sendrook_engine::EngineError as E;
    vec![
        (E::AiDisabled, "ai.disabled", vec![]),
        (
            E::AiKeyMissing {
                provider: "gateway".into(),
            },
            "ai.key_missing",
            vec![("provider", "gateway")],
        ),
        (
            E::AiModelMissing {
                provider: "openai".into(),
            },
            "ai.model_missing",
            vec![("provider", "openai")],
        ),
        (E::AiQuestionEmpty, "ai.question_empty", vec![]),
        (
            E::AiEndpointMissing {
                provider: "gateway".into(),
            },
            "ai.endpoint_missing",
            vec![("provider", "gateway")],
        ),
        (
            E::AiHeaderInvalid {
                name: "Authorization".into(),
            },
            "ai.header_invalid",
            vec![("name", "Authorization")],
        ),
        (
            E::AiTimeoutInvalid { secs: "0".into() },
            "ai.timeout_invalid",
            vec![("secs", "0")],
        ),
        (
            E::AiEndpointInvalid {
                url: "ftp://gw.example/v1/messages".into(),
            },
            "ai.endpoint_invalid",
            vec![("url", "ftp://gw.example/v1/messages")],
        ),
        (
            E::AiEndpointInsecure {
                url: "http://gw.example/v1/messages".into(),
            },
            "ai.endpoint_insecure",
            vec![("url", "http://gw.example/v1/messages")],
        ),
        (E::AiKeyInvalid, "ai.key_invalid", vec![]),
        (
            E::AiModelNotFound {
                model: "m-9".into(),
            },
            "ai.model_not_found",
            vec![("model", "m-9")],
        ),
        (
            E::AiRateLimited {
                retry_after: "7".into(),
            },
            "ai.rate_limited",
            vec![("retry_after", "7")],
        ),
        (
            E::AiProviderError {
                status: "500".into(),
                message: "boom".into(),
            },
            "ai.provider_error",
            vec![("status", "500"), ("message", "boom")],
        ),
        (
            E::AiUnreachable {
                endpoint: "http://127.0.0.1:9/v1/messages".into(),
                cause: "http.connect_refused".into(),
            },
            "ai.unreachable",
            vec![
                ("endpoint", "http://127.0.0.1:9/v1/messages"),
                ("cause", "http.connect_refused"),
            ],
        ),
        (
            E::AiTimeout {
                phase: "idle".into(),
                secs: "1".into(),
            },
            "ai.timeout",
            vec![("phase", "idle"), ("secs", "1")],
        ),
        (E::AiPreviewExpired, "ai.preview_expired", vec![]),
        (E::AiBusy, "ai.busy", vec![]),
        (
            E::AiInvalidOutput {
                kind: "assertions".into(),
                reason: "json".into(),
            },
            "ai.invalid_output",
            vec![("kind", "assertions"), ("reason", "json")],
        ),
        (
            E::AiModelsUnavailable {
                provider: "ollama".into(),
                cause: "http.connect_refused".into(),
            },
            "ai.models_unavailable",
            vec![("provider", "ollama"), ("cause", "http.connect_refused")],
        ),
    ]
}

/// The stated argument names of `code`, error or warning.
fn stated(code: &str) -> &'static [&'static str] {
    if code == "ai.rate_limited" {
        return &["retry_after"];
    }
    AI_ERROR_CODES
        .iter()
        .chain(AI_WARNING_CODES)
        .find(|(c, _, _)| *c == code)
        .map(|(_, names, _)| *names)
        .unwrap_or_else(|| panic!("unexpected code {code}"))
}

/// The message block of `code`: its `key =` line and the indented lines under it.
fn block(source: &str, code: &str) -> String {
    let key = code.replace('.', "-");
    let mut lines = source.lines().skip_while(|line| {
        line.split_once('=')
            .is_none_or(|(id, _)| id.trim() != key || line.starts_with(' '))
    });
    let first = lines.next().unwrap_or_else(|| panic!("no key for {code}"));
    std::iter::once(first)
        .chain(lines.take_while(|line| line.starts_with(' ')))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of the variant line `[name] …` (or `*[name] …`) in `block`.
fn variant<'b>(block: &'b str, name: &str) -> Option<&'b str> {
    block.lines().find_map(|line| {
        line.trim()
            .trim_start_matches('*')
            .strip_prefix(&format!("[{name}]"))
            .map(str::trim)
    })
}

// ---- AC-02.a ----

#[test]
fn ac02_a_ai_codes_are_in_their_table_and_never_in_both() {
    let errors = AI_ERROR_CODES
        .iter()
        .map(|(code, _, _)| *code)
        .chain(["ai.rate_limited"]);
    for code in errors {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
        assert!(!WARNING_CODES.contains(&code), "{code} is also a warning");
    }
    for (code, _, _) in AI_WARNING_CODES {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
        assert!(!ERROR_CODES.contains(code), "{code} is also an error");
    }
    assert!(WARNING_CODES.contains(&"ai.reply_truncated"));
    assert!(!ERROR_CODES.contains(&"ai.reply_truncated"));
}

#[test]
fn ac02_a_ai_codes_are_listed_once() {
    for table in [ERROR_CODES, WARNING_CODES] {
        let ai: Vec<&str> = table
            .iter()
            .copied()
            .filter(|code| code.starts_with("ai."))
            .collect();
        let unique: BTreeSet<&str> = ai.iter().copied().collect();
        assert_eq!(ai.len(), unique.len(), "duplicates in {ai:?}");
    }
}

// ---- AC-02.b ----

#[test]
fn ac02_b_every_ai_error_variant_has_its_code_and_args() {
    let mut seen = BTreeSet::new();
    for (error, code, expected) in ai_errors() {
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
    // Every stated variant: 16 plain errors, `ai.rate_limited`, two warnings with a variant.
    assert_eq!(seen.len(), AI_ERROR_CODES.len() + 1 + 2);
}

#[test]
fn ac02_b_model_not_found_answers_its_model() {
    let error = EngineError::AiModelNotFound {
        model: "m-9".into(),
    };
    assert_eq!(error.code(), "ai.model_not_found");
    let args = error.args();
    assert_eq!(args.len(), 1, "{args:?}");
    assert_eq!(args.get("model").map(String::as_str), Some("m-9"));
}

// ---- AC-02.c ----

#[test]
fn ac02_c_ai_keys_have_the_contract_sentence_in_en_and_a_translation_in_vi() {
    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in AI_ERROR_CODES.iter().chain(AI_WARNING_CODES) {
        let line = sentence(&en, code);
        assert_eq!(line, *english, "en {code}");
        let used: BTreeSet<&str> = names.iter().copied().collect();
        assert_eq!(variables(line), used, "en {code} variables");
        assert!(!line.contains('—'), "en {code} has em dash: {line}");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        assert!(!local.contains('—'), "vi {code} has em dash: {local}");
        assert_eq!(variables(local), used, "vi {code} variables");
    }
}

#[test]
fn ac02_c_rate_limited_selects_on_retry_after_in_en_and_vi() {
    let (later, in_secs) = RATE_LIMITED;
    let en = block(&errors_ftl("en"), "ai.rate_limited");
    assert!(en.contains("$retry_after ->"), "en select: {en}");
    assert_eq!(variant(&en, "0"), Some(later), "en [0]: {en}");
    assert_eq!(variant(&en, "other"), Some(in_secs), "en *[other]: {en}");
    assert!(en.contains("*[other]"), "en default variant: {en}");
    assert!(!en.contains('—'), "en has em dash: {en}");
    let vi = block(&errors_ftl("vi"), "ai.rate_limited");
    assert!(vi.contains("$retry_after ->"), "vi select: {vi}");
    assert!(vi.contains("*[other]"), "vi default variant: {vi}");
    let zero = variant(&vi, "0").unwrap_or_else(|| panic!("vi [0]: {vi}"));
    let other = variant(&vi, "other").unwrap_or_else(|| panic!("vi *[other]: {vi}"));
    assert_ne!(zero, later, "vi [0] is the English sentence");
    assert_ne!(other, in_secs, "vi *[other] is the English sentence");
    assert_eq!(
        variables(other),
        BTreeSet::from(["retry_after"]),
        "vi *[other] variables"
    );
    assert!(!vi.contains('—'), "vi has em dash: {vi}");
}
