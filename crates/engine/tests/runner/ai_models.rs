//! `AiService::ai_models` and `AiService::ai_test_connection` through a fake provider.
//!
//! Clause map:
//! - AC-33.a: `ac33_a_gateway_lists_models_with_bearer_version_and_custom_headers`
//! - AC-33.b: `ac33_b_anthropic_and_openai_list_v1_models_with_their_key_header`,
//!   `ac33_b_ollama_lists_api_tags_names`
//! - AC-33.c: `ac33_c_listing_models_does_not_write_settings`
//! - AC-33.d: `ac33_d_status_500_closed_port_or_non_json_is_a_warning`,
//!   `ac33_d_no_key_is_a_key_missing_warning_without_request`
//! - AC-33.e: `ac33_e_insecure_base_or_credential_header_warns_without_request`,
//!   `ac33_e_a_redirect_warns_and_is_not_followed`,
//!   `ac33_e_the_log_holds_no_key`
//! - AC-33.f: `ac33_f_an_empty_model_list_still_lists`
//! - AC-34.a, b: `ac34_a_b_test_connection_sends_only_ping_with_the_first_model`
//! - AC-34.b: `ac34_b_test_connection_records_no_history_or_console`
//! - AC-34.c: `ac34_c_gateway_uses_its_scheme_and_custom_headers`,
//!   `ac34_c_ollama_without_key_connects`
//! - AC-34.d: `ac34_d_status_401_closed_port_or_no_model_are_errors`
//! - AC-34.e: `ac34_e_insecure_base_or_credential_header_is_refused_without_request`,
//!   `ac34_e_a_redirect_is_a_provider_error_and_not_followed` (also: the log holds
//!   neither the key nor `ping`)

use std::collections::BTreeMap;

use sendrook_ai::{ANTHROPIC_VERSION, AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    AiConnection, AiModels, AiProvider, ConsoleFilter, HistoryQuery, NewItem, ParentRef,
    RequestEdit, RequestKind, SecretScope, SendContext, SettingsSnapshot, UserSettings,
    WorkspaceTemplate,
};
use sendrook_test_support::ai::{
    Captured, EchoServer, FakeFormat, FakeProvider, FakeScript, Recorder, closed_port,
};
use sendrook_test_support::trace;
use serde_json::Value;

use crate::ai_support::{ANT_KEY, Machine, REFUSAL_HEAD_MS, TOKEN, machine, machine_with_head};

/// The gateway key of AC-33.a / AC-05.c.
const GW_KEY: &str = "sk-gw-1";
/// An OpenAI key (any non-empty value; AC-33.b names only the `Bearer` form).
const OA_KEY: &str = "sk-oa-1";
/// The insecure base of AC-33.e / AC-34.e.
const INSECURE: &str = "http://api.example.test";

type Args = BTreeMap<String, String>;

/// The code and args of an error result.
fn fail<T: std::fmt::Debug>(r: Result<T, EngineError>) -> (String, Args) {
    match r {
        Ok(v) => panic!("expected an error, got {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

/// Applies `f` to the current settings of `engine` and saves them.
fn update(
    engine: &Engine,
    f: impl FnOnce(&mut UserSettings),
) -> Result<SettingsSnapshot, EngineError> {
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    f(&mut settings);
    engine.set_user_settings_checked(settings, snapshot.revision)
}

fn key_of(provider: AiProvider) -> Option<&'static str> {
    match provider {
        AiProvider::Gateway => Some(GW_KEY),
        AiProvider::Anthropic => Some(ANT_KEY),
        AiProvider::OpenAi => Some(OA_KEY),
        AiProvider::Ollama => None,
    }
}

/// The default script of P on the wire of `provider` (models `m-a`, `m-b`).
fn script(provider: AiProvider) -> FakeScript {
    let format = match provider {
        AiProvider::Gateway | AiProvider::Anthropic => FakeFormat::Anthropic,
        AiProvider::OpenAi => FakeFormat::OpenAi,
        AiProvider::Ollama => FakeFormat::Ollama,
    };
    FakeScript {
        format,
        ..FakeScript::default()
    }
}

/// Machine E with W open (requests to server S), `provider` on with base P (models
/// `["m-1"]`; the gateway also Bearer + `X-Tenant: t1`, see `Machine::enable`) and its
/// key saved.
struct Fx {
    m: Machine,
    _s: EchoServer,
    p: FakeProvider,
}

impl Fx {
    fn engine(&self) -> &Engine {
        &self.m.engine
    }

    async fn models(&self, provider: AiProvider) -> AiModels {
        self.m.ai.ai_models(self.engine(), provider).await.unwrap()
    }
}

async fn ready_with(provider: AiProvider, script: FakeScript) -> Fx {
    let s = EchoServer::start().await;
    let p = FakeProvider::start(script).await;
    let m = machine().await;
    m.workspace(&s.url()).await;
    m.enable(provider, &p.base_url());
    if let Some(key) = key_of(provider) {
        m.set_key(provider, key).await;
    }
    Fx { m, _s: s, p }
}

async fn ready(provider: AiProvider) -> Fx {
    ready_with(provider, script(provider)).await
}

fn header<'a>(c: &'a Captured, name: &str) -> Option<&'a str> {
    (c.headers.iter())
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn only(p: &FakeProvider) -> Captured {
    let got = p.requests();
    assert_eq!(got.len(), 1, "requests: {got:?}");
    got.into_iter().next().unwrap()
}

/// Nothing discovered and exactly one warning `ai.models_unavailable {provider, cause}`;
/// returns its `cause`.
fn unavailable(m: &AiModels, provider: AiProvider) -> String {
    assert!(m.discovered.is_empty(), "{m:?}");
    assert_eq!(m.warnings.len(), 1, "{m:?}");
    let w = &m.warnings[0];
    assert_eq!(w.code, "ai.models_unavailable", "{w:?}");
    assert_eq!(
        w.args.get("provider").map(String::as_str),
        Some(provider.as_str()),
        "{w:?}"
    );
    w.args.get("cause").cloned().expect("a cause arg")
}

// ---------------------------------------------------------------- AC-33

#[tokio::test(flavor = "multi_thread")]
async fn ac33_a_gateway_lists_models_with_bearer_version_and_custom_headers() {
    let fx = ready(AiProvider::Gateway).await;
    let m = fx.models(AiProvider::Gateway).await;
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("GET", "/v1/models")
    );
    assert_eq!(
        header(&got, "authorization"),
        Some(format!("Bearer {GW_KEY}").as_str())
    );
    assert_eq!(header(&got, "anthropic-version"), Some(ANTHROPIC_VERSION));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));
    // `configured` = `ai.gateway.models`, which `Machine::enable` sets to `["m-1"]`.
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
async fn ac33_b_anthropic_and_openai_list_v1_models_with_their_key_header() {
    for (provider, name, value) in [
        (AiProvider::Anthropic, "x-api-key", ANT_KEY.to_owned()),
        (
            AiProvider::OpenAi,
            "authorization",
            format!("Bearer {OA_KEY}"),
        ),
    ] {
        let fx = ready(provider).await;
        let m = fx.models(provider).await;
        let got = only(&fx.p);
        assert_eq!(
            (got.method.as_str(), got.path.as_str()),
            ("GET", "/v1/models"),
            "{provider:?}"
        );
        assert_eq!(header(&got, name), Some(value.as_str()), "{provider:?}");
        assert_eq!(m.discovered, ["m-a", "m-b"], "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_b_ollama_lists_api_tags_names() {
    // The fake answers `{"models":[{"name":"llama3.2"}]}` on the Ollama route.
    let s = FakeScript {
        models: vec!["llama3.2".into()],
        ..script(AiProvider::Ollama)
    };
    let fx = ready_with(AiProvider::Ollama, s).await;
    let m = fx.models(AiProvider::Ollama).await;
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("GET", "/api/tags")
    );
    assert_eq!(m.discovered, ["llama3.2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_c_listing_models_does_not_write_settings() {
    let fx = ready(AiProvider::Gateway).await;
    let before = fx.engine().user_settings_snapshot().revision;
    fx.models(AiProvider::Gateway).await;
    assert_eq!(fx.engine().user_settings_snapshot().revision, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_d_status_500_closed_port_or_non_json_is_a_warning() {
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
        let fx = ready_with(AiProvider::Anthropic, s).await;
        let r = fx.m.ai.ai_models(fx.engine(), AiProvider::Anthropic).await;
        unavailable(&r.unwrap(), AiProvider::Anthropic);
    }
    let fx = ready(AiProvider::Anthropic).await;
    let closed = format!("http://127.0.0.1:{}", closed_port());
    fx.m.enable(AiProvider::Anthropic, &closed);
    let r = fx.m.ai.ai_models(fx.engine(), AiProvider::Anthropic).await;
    let cause = unavailable(&r.unwrap(), AiProvider::Anthropic);
    assert!(!cause.is_empty(), "an empty cause");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_d_no_key_is_a_key_missing_warning_without_request() {
    for provider in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
    ] {
        let s = EchoServer::start().await;
        let p = FakeProvider::start(script(provider)).await;
        let m = machine().await;
        m.workspace(&s.url()).await;
        m.enable(provider, &p.base_url());
        let r = m.ai.ai_models(&m.engine, provider).await;
        let cause = unavailable(&r.unwrap(), provider);
        assert_eq!(cause, "ai.key_missing", "{provider:?}");
        assert!(p.requests().is_empty(), "{provider:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_e_insecure_base_or_credential_header_warns_without_request() {
    let fx = ready(AiProvider::Gateway).await;
    let base = fx.p.base_url();
    fx.m.enable(AiProvider::Gateway, INSECURE);
    let m = fx.models(AiProvider::Gateway).await;
    assert_eq!(unavailable(&m, AiProvider::Gateway), "ai.endpoint_insecure");

    fx.m.enable(AiProvider::Gateway, &base);
    update(fx.engine(), |s| {
        (s.ai.gateway.custom_headers).insert("Authorization".into(), "x".into());
    })
    .unwrap();
    let m = fx.models(AiProvider::Gateway).await;
    assert_eq!(unavailable(&m, AiProvider::Gateway), "ai.header_invalid");
    assert!(fx.p.requests().is_empty(), "{:?}", fx.p.requests());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_e_a_redirect_warns_and_is_not_followed() {
    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Gateway)
    };
    let fx = ready_with(AiProvider::Gateway, s).await;
    let m = fx.models(AiProvider::Gateway).await;
    unavailable(&m, AiProvider::Gateway);
    assert_eq!(r.hits(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_e_the_log_holds_no_key() {
    let mark = trace::mark();
    let fx = ready(AiProvider::Gateway).await;
    let m = fx.models(AiProvider::Gateway).await;
    assert_eq!(m.discovered, ["m-a", "m-b"]);
    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Gateway)
    };
    let fx = ready_with(AiProvider::Gateway, s).await;
    fx.models(AiProvider::Gateway).await;
    assert!(
        !trace::since(mark).contains(GW_KEY),
        "the log holds the key"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac33_f_an_empty_model_list_still_lists() {
    let fx = ready(AiProvider::Gateway).await;
    update(fx.engine(), |s| s.ai.gateway.models = vec![]).unwrap();
    let m = fx.models(AiProvider::Gateway).await;
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("GET", "/v1/models")
    );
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
async fn ac34_a_b_test_connection_sends_only_ping_with_the_first_model() {
    // W holds `Post JSON` = `POST {S}/post`, auth Bearer `{{token}}`, secret `token =
    // s3cret` (`Machine::workspace`); `Machine::enable` sets models `["m-1"]`.
    let fx = ready(AiProvider::Anthropic).await;
    let c =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(
        c.unwrap(),
        AiConnection {
            model: "m-1".into(),
            status: 200
        }
    );
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
    let body: Value = serde_json::from_slice(&got.body).unwrap();
    assert_eq!(body["model"], "m-1");
    assert_eq!(body["max_tokens"], 1);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1, "{body}");
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[0]["content"], "ping");
    assert!(body.get("system").is_none_or(|s| s == ""), "system: {body}");
    let text = String::from_utf8_lossy(&got.body);
    for needle in ["Post JSON", "/post", TOKEN, "{{token}}"] {
        assert!(!text.contains(needle), "the body holds {needle}: {text}");
    }
    // `s3cret` is the value of `ai_support::TOKEN`.
    assert!(!text.contains("s3cret"), "the body holds s3cret: {text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_b_test_connection_records_no_history_or_console() {
    let dir = tempfile::tempdir().unwrap();
    let options = SharedOptions {
        settings_path: Some(dir.path().join("cfg").join("settings.json")),
        data_dir: Some(dir.path().join("data")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let ai = AiService::new(AiLimits {
        head_ms: 300,
        total_ms: 3000,
        reply_bytes: 1024,
        preview_ttl_ms: 60_000,
    });
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine
        .create_workspace(&dir.path().join("w"), "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let s = EchoServer::start().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    update(&engine, |u| {
        u.ai.anthropic.base_url = Some(p.base_url());
        u.ai.anthropic.models = vec!["m-1".into()];
    })
    .unwrap();
    engine
        .secret_set(
            SecretScope::Ai {
                provider: AiProvider::Anthropic,
            },
            "api_key".into(),
            ANT_KEY.into(),
        )
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (id, _) = engine
        .create_request(ParentRef::Collection(shop), "Uuid", None, RequestKind::Http)
        .await
        .unwrap();
    let url = format!("{}/uuid", s.url());
    engine
        .edit_request(id, RequestEdit::Url(url))
        .await
        .unwrap();
    engine
        .send_for_tab("t1", id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    // History is written after the send returns.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut before = records(&engine).await;
    while before.0 == 0 && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        before = records(&engine).await;
    }
    assert!(before.0 >= 1, "history is off: {before:?}");
    let c = ai.ai_test_connection(&engine, AiProvider::Anthropic).await;
    assert_eq!(c.unwrap().status, 200);
    assert_eq!(p.requests().len(), 1);
    assert_eq!(records(&engine).await, before);
}

/// History entries, console revision and console entries of `engine`.
async fn records(engine: &Engine) -> (usize, u64, usize) {
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 500,
    };
    let history = engine.history_list(query).await.unwrap();
    let console = engine.console_list(ConsoleFilter::default());
    (
        history.entries.len(),
        console.revision,
        console.entries.len(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_c_gateway_uses_its_scheme_and_custom_headers() {
    // AC-05.c: scheme bearer, `X-Tenant: t1` (`Machine::enable`).
    let fx = ready(AiProvider::Gateway).await;
    let c =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Gateway)
            .await;
    c.unwrap();
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(
        header(&got, "authorization"),
        Some(format!("Bearer {GW_KEY}").as_str())
    );
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_c_ollama_without_key_connects() {
    // `ready` saves no key for Ollama (`key_of`).
    let fx = ready(AiProvider::Ollama).await;
    let c =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Ollama)
            .await;
    c.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_d_status_401_closed_port_or_no_model_are_errors() {
    let s = FakeScript {
        status: 401,
        ..script(AiProvider::Anthropic)
    };
    let fx = ready_with(AiProvider::Anthropic, s).await;
    let r =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(fail(r).0, "ai.key_invalid");

    let s = EchoServer::start().await;
    let m = machine_with_head(REFUSAL_HEAD_MS).await;
    m.workspace(&s.url()).await;
    m.enable(
        AiProvider::Anthropic,
        &format!("http://127.0.0.1:{}", closed_port()),
    );
    m.set_key(AiProvider::Anthropic, ANT_KEY).await;
    let r =
        m.ai.ai_test_connection(&m.engine, AiProvider::Anthropic)
            .await;
    assert_eq!(fail(r).0, "ai.unreachable");

    let fx = ready(AiProvider::Anthropic).await;
    update(fx.engine(), |s| s.ai.anthropic.models = vec![]).unwrap();
    let r =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Anthropic)
            .await;
    assert_eq!(fail(r).0, "ai.model_missing");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_e_insecure_base_or_credential_header_is_refused_without_request() {
    let fx = ready(AiProvider::Gateway).await;
    let base = fx.p.base_url();
    fx.m.enable(AiProvider::Gateway, INSECURE);
    let r =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Gateway)
            .await;
    assert_eq!(fail(r).0, "ai.endpoint_insecure");
    assert!(fx.p.requests().is_empty(), "{:?}", fx.p.requests());

    fx.m.enable(AiProvider::Gateway, &base);
    update(fx.engine(), |s| {
        (s.ai.gateway.custom_headers).insert("Cookie".into(), "x".into());
    })
    .unwrap();
    let r =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Gateway)
            .await;
    assert_eq!(fail(r).0, "ai.header_invalid");
    assert!(fx.p.requests().is_empty(), "{:?}", fx.p.requests());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac34_e_a_redirect_is_a_provider_error_and_not_followed() {
    let mark = trace::mark();
    let r = Recorder::start().await;
    let s = FakeScript {
        redirect_to: Some(r.url()),
        ..script(AiProvider::Gateway)
    };
    let fx = ready_with(AiProvider::Gateway, s).await;
    let res =
        fx.m.ai
            .ai_test_connection(fx.engine(), AiProvider::Gateway)
            .await;
    let (code, args) = fail(res);
    assert_eq!(code, "ai.provider_error");
    assert_eq!(args.get("status").map(String::as_str), Some("302"));
    assert_eq!(r.hits(), 0);

    let fx = ready(AiProvider::Gateway).await;
    fx.m.ai
        .ai_test_connection(fx.engine(), AiProvider::Gateway)
        .await
        .unwrap();
    let log = trace::since(mark);
    assert!(!log.contains(GW_KEY), "the log holds the key");
    assert!(!log.contains("ping"), "the log holds ping");
}
