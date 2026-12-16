//! `AiService::ai_models` (model discovery: never an error, never a settings write) and
//! `AiService::ai_test_connection` (one fixed `ping` on the wire of the kind, nothing of
//! the workspace), under the same network rules as a send.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-33.a | `ac33_a_gateway_lists_models_with_its_headers` |
//! | AC-33.b | `ac33_b_each_kind_lists_on_its_route` |
//! | AC-33.c | `ac33_c_listing_writes_no_settings` |
//! | AC-33.d | `ac33_d_failures_are_warnings` |
//! | AC-33.e | `ac33_e_unsafe_settings_are_warnings_without_requests` |
//! | AC-33.f | `ac33_f_empty_model_list_still_lists` |
//! | AC-34.a, b | `ac34_a_b_test_connection_sends_only_ping` |
//! | AC-34.c | `ac34_c_gateway_and_ollama_connections` |
//! | AC-34.d | `ac34_d_connection_errors` |
//! | AC-34.e | `ac34_e_unsafe_settings_refuse_the_connection` |

use sendrook_model::{AiConnection, AiModels, AiProvider};
use sendrook_test_support::ai::{FakeProvider, FakeScript, Recorder, closed_port};
use sendrook_test_support::trace;
use serde_json::Value;

use super::support::{
    ANT_KEY, GW_KEY, OA_KEY, SECRET, W, args, body_text, fail, header, must, only, ready,
    ready_with, script, workspace_w,
};

async fn models(w: &W, provider: AiProvider) -> AiModels {
    must(w.e.ai.ai_models(w.engine(), provider).await)
}

/// The one `ai.models_unavailable` warning of `m` (nothing discovered); its args.
fn unavailable(m: &AiModels, provider: &str) -> std::collections::BTreeMap<String, String> {
    assert!(m.discovered.is_empty(), "{m:?}");
    assert_eq!(m.warnings.len(), 1, "{m:?}");
    let w = &m.warnings[0];
    assert_eq!(w.code, "ai.models_unavailable");
    assert_eq!(w.args.get("provider").map(String::as_str), Some(provider));
    assert!(w.args.contains_key("cause"), "{w:?}");
    w.args.clone()
}

// ---------------------------------------------------------------- AC-33

#[tokio::test(flavor = "multi_thread")]
async fn ac33_a_gateway_lists_models_with_its_headers() {
    let (w, p) = ready(AiProvider::Gateway).await;
    let m = models(&w, AiProvider::Gateway).await;
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("GET", "/v1/models")
    );
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-gw-1"));
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));
    assert_eq!(
        m,
        AiModels {
            discovered: vec!["m-a".into(), "m-b".into()],
            configured: vec!["m-1".into()],
            warnings: vec![],
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_b_each_kind_lists_on_its_route() {
    for (provider, name, value) in [
        (AiProvider::Anthropic, "x-api-key", ANT_KEY.to_owned()),
        (
            AiProvider::OpenAi,
            "authorization",
            format!("Bearer {OA_KEY}"),
        ),
    ] {
        let (w, p) = ready(provider).await;
        let m = models(&w, provider).await;
        let got = only(&p);
        assert_eq!(
            (got.method.as_str(), got.path.as_str()),
            ("GET", "/v1/models")
        );
        assert_eq!(header(&got, name), Some(value.as_str()), "{provider:?}");
        assert_eq!(m.discovered, ["m-a", "m-b"], "{provider:?}");
        assert!(m.warnings.is_empty(), "{m:?}");
    }
    let s = FakeScript {
        models: vec!["llama3.2".into()],
        ..script(AiProvider::Ollama)
    };
    let (w, p) = ready_with(AiProvider::Ollama, s).await;
    let m = models(&w, AiProvider::Ollama).await;
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("GET", "/api/tags")
    );
    assert_eq!(m.discovered, ["llama3.2"]);
    assert!(m.warnings.is_empty(), "{m:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_c_listing_writes_no_settings() {
    let (w, _p) = ready(AiProvider::Gateway).await;
    let revision = w.e.revision();
    let bytes = std::fs::read(w.e.settings_file()).unwrap();
    models(&w, AiProvider::Gateway).await;
    assert_eq!(w.e.revision(), revision);
    assert_eq!(std::fs::read(w.e.settings_file()).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_d_failures_are_warnings() {
    for s in [
        FakeScript {
            models_status: 500,
            ..script(AiProvider::Anthropic)
        },
        FakeScript {
            models_body: Some("not json".into()),
            ..script(AiProvider::Anthropic)
        },
    ] {
        let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
        unavailable(&models(&w, AiProvider::Anthropic).await, "anthropic");
    }
    let w = workspace_w().await;
    w.ready(
        AiProvider::Anthropic,
        &format!("http://127.0.0.1:{}", closed_port()),
    )
    .await;
    unavailable(&models(&w, AiProvider::Anthropic).await, "anthropic");

    let w = workspace_w().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    w.e.enable(AiProvider::Gateway, &p.base_url());
    let a = unavailable(&models(&w, AiProvider::Gateway).await, "gateway");
    assert_eq!(a.get("cause").map(String::as_str), Some("ai.key_missing"));
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_e_unsafe_settings_are_warnings_without_requests() {
    let mark = trace::mark();
    let (w, p) = ready(AiProvider::Gateway).await;
    let base = p.base_url();
    w.e.enable(AiProvider::Gateway, "http://api.example.test");
    let a = unavailable(&models(&w, AiProvider::Gateway).await, "gateway");
    assert_eq!(
        a.get("cause").map(String::as_str),
        Some("ai.endpoint_insecure")
    );

    must(w.e.update(|s| {
        super::support::enable_in(&mut s.ai, AiProvider::Gateway, &base);
        s.ai.gateway
            .custom_headers
            .insert("Authorization".into(), "x".into());
    }));
    let a = unavailable(&models(&w, AiProvider::Gateway).await, "gateway");
    assert_eq!(
        a.get("cause").map(String::as_str),
        Some("ai.header_invalid")
    );
    assert!(p.requests().is_empty());

    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Gateway)
    };
    let (w, _p) = ready_with(AiProvider::Gateway, s).await;
    unavailable(&models(&w, AiProvider::Gateway).await, "gateway");
    assert_eq!(r.hits(), 0);
    assert!(!trace::since(mark).contains(GW_KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_f_empty_model_list_still_lists() {
    let (w, p) = ready(AiProvider::Gateway).await;
    must(w.e.update(|s| s.ai.gateway.models = vec![]));
    let m = models(&w, AiProvider::Gateway).await;
    assert_eq!(only(&p).path, "/v1/models");
    assert_eq!(
        m,
        AiModels {
            discovered: vec!["m-a".into(), "m-b".into()],
            configured: vec![],
            warnings: vec![],
        }
    );
}

// ---------------------------------------------------------------- AC-34

#[tokio::test(flavor = "multi_thread")]
async fn ac34_a_b_test_connection_sends_only_ping() {
    let (w, p) = ready(AiProvider::Anthropic).await;
    w.send(w.post_json).await;
    let before = w.traces().await;
    let c = must(
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Anthropic)
            .await,
    );
    assert_eq!(
        c,
        AiConnection {
            model: "m-1".into(),
            status: 200
        }
    );
    let got = only(&p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
    let body: Value = serde_json::from_slice(&got.body).unwrap();
    assert_eq!(body["model"], "m-1");
    assert_eq!(body["max_tokens"], 1);
    assert_eq!(
        body["messages"],
        serde_json::json!([{"role": "user", "content": "ping"}])
    );
    assert!(body.get("system").is_none_or(|s| s == ""), "system: {body}");
    let text = body_text(&got);
    for needle in ["Post JSON", "/post", SECRET, "{{token}}"] {
        assert!(!text.contains(needle), "body holds {needle}: {text}");
    }
    assert_eq!(w.traces().await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_c_gateway_and_ollama_connections() {
    let (w, p) = ready(AiProvider::Gateway).await;
    let c = must(
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Gateway)
            .await,
    );
    assert_eq!(c.status, 200);
    let got = only(&p);
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-gw-1"));
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));

    let (w, p) = ready(AiProvider::Ollama).await;
    let c = must(
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Ollama)
            .await,
    );
    assert_eq!(c.model, "m-1");
    let got = only(&p);
    assert_eq!(got.path, "/api/chat");
    let body: Value = serde_json::from_slice(&got.body).unwrap();
    assert_eq!(body["options"]["num_predict"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_d_connection_errors() {
    let s = FakeScript {
        status: 401,
        ..script(AiProvider::Anthropic)
    };
    let (w, _p) = ready_with(AiProvider::Anthropic, s).await;
    let r =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(fail(r).0, "ai.key_invalid");

    let w = workspace_w().await;
    w.ready(
        AiProvider::Anthropic,
        &format!("http://127.0.0.1:{}", closed_port()),
    )
    .await;
    let r =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(fail(r).0, "ai.unreachable");

    let (w, p) = ready(AiProvider::Anthropic).await;
    must(w.e.update(|s| s.ai.anthropic.models = vec![]));
    let r =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(
        fail(r),
        (
            "ai.model_missing".into(),
            args(&[("provider", "anthropic")])
        )
    );
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_e_unsafe_settings_refuse_the_connection() {
    let mark = trace::mark();
    let (w, p) = ready(AiProvider::Gateway).await;
    let base = p.base_url();
    w.e.enable(AiProvider::Gateway, "http://api.example.test");
    let r =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Gateway)
            .await;
    assert_eq!(fail(r).0, "ai.endpoint_insecure");
    must(w.e.update(|s| {
        super::support::enable_in(&mut s.ai, AiProvider::Gateway, &base);
        s.ai.gateway
            .custom_headers
            .insert("Cookie".into(), "x".into());
    }));
    let r =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Gateway)
            .await;
    assert_eq!(
        fail(r),
        ("ai.header_invalid".into(), args(&[("name", "Cookie")]))
    );
    assert!(p.requests().is_empty());

    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Gateway)
    };
    let (w, _p) = ready_with(AiProvider::Gateway, s).await;
    let res =
        w.e.ai
            .ai_test_connection(w.engine(), AiProvider::Gateway)
            .await;
    let (code, a) = fail(res);
    assert_eq!(code, "ai.provider_error");
    assert_eq!(a.get("status").map(String::as_str), Some("302"));
    assert_eq!(r.hits(), 0);
    let log = trace::since(mark);
    assert!(
        !log.contains(GW_KEY) && !log.contains("ping"),
        "log holds the key or ping"
    );
}
