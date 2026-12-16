//! The assistant model through serde: provider and auth scheme names, settings without
//! `ai`, the key scope, the event and segment tags, unknown keys kept, unknown kinds
//! refused.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-01.a | `ac01_a_provider_and_scheme_names` |
//! | AC-01.b | `ac01_b_settings_without_ai_read_default_and_write_no_ai` |
//! | AC-01.c | `ac01_c_ai_secret_scope_json` |
//! | AC-01.d | `ac01_d_event_and_segment_tags` |
//! | AC-01.e | `ac01_e_gateway_round_trip_keeps_unknown_keys` |
//! | AC-01.f | `ac01_f_unknown_provider_is_refused` |

use std::collections::BTreeMap;

use sendrook_model::{
    AiArtifact, AiArtifactKind, AiAuthScheme, AiEvent, AiProvider, AiResult, AiSegment, AiSettings,
    ErrorInfo, SecretScope, UserSettings,
};
use serde_json::{Value, json};

use super::support::ALL;

/// The JSON of a value.
macro_rules! to {
    ($v:expr) => {
        serde_json::to_value($v).unwrap()
    };
}

#[test]
fn ac01_a_provider_and_scheme_names() {
    let names = ["gateway", "anthropic", "openai", "ollama"];
    for (p, name) in ALL.into_iter().zip(names) {
        assert_eq!(to!(&p), json!(name));
        assert_eq!(
            serde_json::from_value::<AiProvider>(json!(name)).unwrap(),
            p
        );
        assert_eq!(p.as_str(), name);
        assert_eq!(p.needs_key(), p != AiProvider::Ollama, "{name}");
    }
    for (s, name) in [
        (AiAuthScheme::Bearer, "bearer"),
        (AiAuthScheme::XApiKey, "x_api_key"),
    ] {
        assert_eq!(to!(&s), json!(name));
        assert_eq!(
            serde_json::from_value::<AiAuthScheme>(json!(name)).unwrap(),
            s
        );
    }
    assert_eq!(AiAuthScheme::default(), AiAuthScheme::Bearer);
}

#[test]
fn ac01_b_settings_without_ai_read_default_and_write_no_ai() {
    let old: UserSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.ai, AiSettings::default());
    assert_eq!(old.ai.provider, None);
    assert_eq!(old.ai.stream_idle_timeout_sec, 60);
    for p in ALL {
        assert!(old.ai.models(p).is_empty(), "{p:?} models");
        assert_eq!(old.ai.base_url(p), None, "{p:?} base");
    }
    assert!(old.ai.is_default());
    let written = to!(&old);
    assert!(written.get("ai").is_none(), "{written}");

    let mut on = old;
    on.ai.provider = Some(AiProvider::Ollama);
    assert_eq!(to!(&on)["ai"], json!({"provider": "ollama"}));
}

#[test]
fn ac01_c_ai_secret_scope_json() {
    let scope = SecretScope::Ai {
        provider: AiProvider::Gateway,
    };
    let v = json!({"type": "ai", "provider": "gateway"});
    assert_eq!(to!(&scope), v);
    assert_eq!(serde_json::from_value::<SecretScope>(v).unwrap(), scope);
}

#[test]
fn ac01_d_event_and_segment_tags() {
    let delta = AiEvent::Delta { text: "a".into() };
    assert_eq!(to!(&delta), json!({"type": "delta", "text": "a"}));
    assert_eq!(
        serde_json::from_value::<AiEvent>(json!({"type": "delta", "text": "a"})).unwrap(),
        delta
    );
    let result = AiResult {
        text: "Hello".into(),
        segments: vec![
            AiSegment::Text { text: "t".into() },
            AiSegment::Code {
                lang: "json".into(),
                text: "{}".into(),
            },
        ],
        warnings: vec![],
    };
    let events = [
        (AiEvent::Done { result }, "done"),
        (
            AiEvent::Failed {
                error: ErrorInfo {
                    code: "ai.key_invalid".into(),
                    message: "m".into(),
                    detail: BTreeMap::new(),
                },
            },
            "failed",
        ),
        (AiEvent::Cancelled { text: "Hel".into() }, "cancelled"),
    ];
    for (event, tag) in events {
        let v = to!(&event);
        assert_eq!(v["type"], tag, "{v}");
        assert_eq!(serde_json::from_value::<AiEvent>(v).unwrap(), event);
    }
    let done = to!(&AiEvent::Done {
        result: AiResult {
            text: String::new(),
            segments: vec![
                AiSegment::Text { text: "t".into() },
                AiSegment::Code {
                    lang: "json".into(),
                    text: "{}".into(),
                },
            ],
            warnings: vec![],
        },
    });
    assert_eq!(done["result"]["segments"][0]["type"], "text");
    assert_eq!(done["result"]["segments"][1]["type"], "code");

    let artifact = AiSegment::Artifact(Box::new(AiArtifact {
        kind: AiArtifactKind::Assertions,
        raw: "[]".into(),
        copy_text: "[]".into(),
        request: None,
        assertions: vec![],
        results: vec![],
        script: None,
        problems: vec![],
    }));
    let v = to!(&artifact);
    assert_eq!(v["type"], "artifact", "{v}");
    assert_eq!(v["kind"], "assertions", "{v}");
    assert_eq!(serde_json::from_value::<AiSegment>(v).unwrap(), artifact);
    for (kind, name) in [
        (AiArtifactKind::Request, "request"),
        (AiArtifactKind::Assertions, "assertions"),
        (AiArtifactKind::Test, "test"),
    ] {
        assert_eq!(to!(&kind), json!(name));
    }
}

#[test]
fn ac01_e_gateway_round_trip_keeps_unknown_keys() {
    let text = r#"{"ai":{"provider":"gateway","gateway":{"base_url":"https://gw.example","custom_headers":{"X-Tenant":"t1","A-Route":"r"},"models":["m-1"],"x":1},"y":2}}"#;
    let s: UserSettings = serde_json::from_str(text).unwrap();
    let gw = &s.ai.gateway;
    assert_eq!(s.ai.provider, Some(AiProvider::Gateway));
    assert_eq!(gw.base_url, "https://gw.example");
    assert_eq!(gw.auth_scheme, AiAuthScheme::Bearer);
    assert_eq!(gw.models, ["m-1"]);
    assert_eq!(
        gw.custom_headers.get("X-Tenant").map(String::as_str),
        Some("t1")
    );
    assert_eq!(gw.extra.get("x"), Some(&json!(1)));
    assert_eq!(s.ai.extra.get("y"), Some(&json!(2)));

    let written = serde_json::to_string(&s).unwrap();
    let v: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(v["ai"]["gateway"]["x"], json!(1), "{written}");
    assert_eq!(v["ai"]["y"], json!(2), "{written}");
    assert_eq!(v["ai"]["gateway"]["custom_headers"]["X-Tenant"], "t1");
    let (a, x) = (
        written.find("\"A-Route\"").unwrap(),
        written.find("\"X-Tenant\"").unwrap(),
    );
    assert!(a < x, "custom_headers not in key order: {written}");
    let again: UserSettings = serde_json::from_str(&written).unwrap();
    assert_eq!(again.ai, s.ai);
}

#[test]
fn ac01_f_unknown_provider_is_refused() {
    let r = serde_json::from_str::<UserSettings>(r#"{"ai":{"provider":"bedrock"}}"#);
    assert!(r.is_err(), "{r:?}");
}
