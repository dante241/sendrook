//! `AiService::ai_send`: the reply stream, its limits and network rules, through a fake provider.
//!
//! Clause map:
//! - AC-03.a: default settings → `ai_prepare` `ai.disabled`, P receives 0 requests
//! - AC-03.b: `models []` or first model `"  "` → `ai.model_missing {provider:"anthropic"}`
//! - AC-03.c: gateway `base_url ""` → `ai.endpoint_missing {provider:"gateway"}`; base
//!   `"ht!tp://x"` / `"ftp://h"` → `ai.endpoint_invalid {url}`
//! - AC-03.d: gateway/Anthropic/OpenAI `http://api.example.test` → `ai.endpoint_insecure
//!   {url}`; `http://127.0.0.1:<port>`, `http://localhost:<port>` and Ollama
//!   `http://10.0.0.5:11434` pass
//! - AC-03.e: gateway custom header `Authorization`, `x-api-key`, `Cookie`,
//!   `Proxy-Authorization`, `anthropic-version`, `"a b"` → `ai.header_invalid {name}`
//! - AC-03.f: no key → `ai_prepare` Ok, `ai_send` `Err ai.key_missing {provider}`, P 0
//! - AC-04.d: key `""` → `ai_send` `Err ai.key_missing`, P 0
//! - AC-04.f: `UnavailableStore` → `ai_send` `Err ai.key_missing`, P 0
//! - AC-05.b–f: Anthropic / gateway wire through P, events, preview headers (every header
//!   sent, transport ones included, in wire order), endpoints
//! - AC-06.b–d: OpenAI wire through P, `/compat` base, default endpoint
//! - AC-07.b–c: Ollama wire through P, line over 1 MiB, default endpoint
//! - AC-08.a–e: nothing sent before `ai_send`, preview = what is sent, one send, TTL,
//!   changed settings, 16 previews kept
//! - AC-09.a, e: the body P receives holds no secret; `sk-ant-1` only in `x-api-key`
//! - AC-12.a–d: no proxy for loopback, TLS always checked, no redirect, no cookie
//! - AC-13 (statuses through P), AC-13.b–d: provider errors, mid-stream errors, closed port
//! - AC-14.a–f: head / idle / total timeouts, cancel, reply cut, idle timeout range
//! - AC-19.a: the second question does not carry the first reply
//! - AC-20.a–b: nothing recorded; the log holds no secret, question, body or reply
//! - AC-04.a/b/c/e, 05.a, 06.a, 07.a, 09.b–d/f, 13.a, 19.b–d: tested by T1/T2/T4 (out of scope here)
//!
//! D16 (every test past the wire): `ai_send` returns `Ok(())` after exactly one ending
//! event, which is the last one.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sendrook_ai::{AI_NDJSON_LINE_LIMIT, AiLimits, AiService};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    AiAuthScheme, AiEvent, AiPreview, AiProvider, AiResult, ParentRef, RequestEdit, RequestKind,
    SecretScope, SettingsSnapshot, UserSettings, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore, UnavailableStore};
use sendrook_test_support::ai::{Captured, EchoServer, FakeFormat, FakeProvider, FakeScript};
use tokio::sync::mpsc;

use crate::ai_support::{
    ANT_KEY, HEADER_KEY, Machine, PASSWORD, QUERY_KEY, REFUSAL_HEAD_MS, S_JWT, Shop, TOKEN, ask,
    machine, machine_with_head,
};

#[path = "ai_send/rules.rs"]
mod rules;

const GW_KEY: &str = "sk-gw-1";
const OA_KEY: &str = "sk-oa-1";
/// Bound of reading one reply stream.
const RECV: Duration = Duration::from_secs(5);
/// "No event" window.
const QUIET: Duration = Duration::from_secs(1);

type Args = BTreeMap<String, String>;

fn args(pairs: &[(&str, &str)]) -> Args {
    (pairs.iter())
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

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

/// The default script of P on the wire of `provider` (`Hel`, `lo`).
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

/// Machine E with W open (requests to server S), `provider` on with base P, its key saved.
struct Fx {
    m: Machine,
    s: EchoServer,
    shop: Shop,
    p: FakeProvider,
}

impl Fx {
    fn engine(&self) -> &Engine {
        &self.m.engine
    }

    async fn prepare(&self, question: &str) -> AiPreview {
        self.m
            .ai
            .ai_prepare(self.engine(), ask(None, None, question))
            .await
            .unwrap()
    }

    async fn send(&self, preview_id: &str) -> Sent {
        send(
            &self.m.ai,
            self.engine(),
            preview_id,
            CancellationToken::new(),
        )
        .await
    }

    /// Asks `question`, sends the preview and expects `Done`.
    async fn round(&self, question: &str) -> (AiPreview, AiResult) {
        let preview = self.prepare(question).await;
        let sent = self.send(&preview.preview_id).await;
        (preview, sent.done())
    }
}

/// [`Fx`] where P runs `script`; the base of `provider` is P's base followed by `tail`.
async fn ready_at(provider: AiProvider, script: FakeScript, tail: &str) -> Fx {
    let s = EchoServer::start().await;
    let p = FakeProvider::start(script).await;
    let m = machine().await;
    let shop = m.workspace(&s.url()).await;
    m.enable(provider, &format!("{}{tail}", p.base_url()));
    if let Some(key) = key_of(provider) {
        m.set_key(provider, key).await;
    }
    Fx { m, s, shop, p }
}

async fn ready_with(provider: AiProvider, script: FakeScript) -> Fx {
    ready_at(provider, script, "").await
}

async fn ready(provider: AiProvider) -> Fx {
    ready_with(provider, script(provider)).await
}

/// What one `ai_send` returned and streamed.
struct Sent {
    result: Result<(), EngineError>,
    events: Vec<AiEvent>,
    /// The channel closed within [`RECV`].
    closed: bool,
}

impl Sent {
    /// Past the wire: `Ok(())` and exactly one ending event, the last one.
    fn ending(&self) -> &AiEvent {
        if let Err(e) = &self.result {
            panic!("ai_send failed: {} {:?}", e.code(), e.args());
        }
        let ends = (self.events.iter())
            .filter(|e| !matches!(e, AiEvent::Delta { .. }))
            .count();
        assert_eq!(ends, 1, "ending events: {:?}", self.events);
        let last = self.events.last().unwrap();
        assert!(
            !matches!(last, AiEvent::Delta { .. }),
            "the ending event is not last: {:?}",
            self.events
        );
        last
    }

    fn done(&self) -> AiResult {
        match self.ending() {
            AiEvent::Done { result } => result.clone(),
            other => panic!("expected Done, got {other:?} in {:?}", self.events),
        }
    }

    /// Code and detail of the `Failed` ending.
    fn failed(&self) -> (String, Args) {
        match self.ending() {
            AiEvent::Failed { error } => (error.code.clone(), error.detail.clone()),
            other => panic!("expected Failed, got {other:?} in {:?}", self.events),
        }
    }

    fn deltas(&self) -> Vec<String> {
        (self.events.iter())
            .filter_map(|e| match e {
                AiEvent::Delta { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Refused before the wire with `code`: no event.
    fn refused(&self, code: &str) {
        match &self.result {
            Ok(()) => panic!("expected {code}, got Ok with {:?}", self.events),
            Err(e) => assert_eq!(e.code(), code, "{:?}", e.args()),
        }
        assert!(self.events.is_empty(), "{:?}", self.events);
    }
}

/// Events of `rx` until the channel closes or [`RECV`] passes.
async fn drain(rx: &mut mpsc::Receiver<AiEvent>) -> (Vec<AiEvent>, bool) {
    let mut events = vec![];
    let until = tokio::time::Instant::now() + RECV;
    loop {
        match tokio::time::timeout_at(until, rx.recv()).await {
            Ok(Some(e)) => events.push(e),
            Ok(None) => return (events, true),
            Err(_) => return (events, false),
        }
    }
}

async fn send(
    ai: &AiService,
    engine: &Engine,
    preview_id: &str,
    cancel: CancellationToken,
) -> Sent {
    let (tx, mut rx) = mpsc::channel(64);
    let (result, (events, closed)) =
        tokio::join!(ai.ai_send(engine, preview_id, tx, cancel), drain(&mut rx));
    Sent {
        result,
        events,
        closed,
    }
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

fn limits() -> AiLimits {
    AiLimits {
        head_ms: 300,
        total_ms: 3000,
        reply_bytes: 1024,
        preview_ttl_ms: 60_000,
    }
}

/// An engine of machine E under `dir` with secret store `store`, history in
/// `<dir>/data`, and an empty workspace at `<dir>/w`; its assistant has `limits`.
async fn bare(dir: &Path, limits: AiLimits, store: Arc<dyn SecretStore>) -> (Engine, AiService) {
    let options = SharedOptions {
        settings_path: Some(dir.join("cfg").join("settings.json")),
        data_dir: Some(dir.join("data")),
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine
        .create_workspace(&dir.join("w"), "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    (engine, AiService::new(limits))
}

/// Anthropic on with base `base` and models `["m-1"]`.
fn anthropic_on(engine: &Engine, base: &str) {
    update(engine, |s| {
        s.ai.provider = Some(AiProvider::Anthropic);
        s.ai.anthropic.base_url = Some(base.into());
        s.ai.anthropic.models = vec!["m-1".into()];
    })
    .unwrap();
}

// ---------------------------------------------------------------- AC-03

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_default_settings_are_disabled_and_nothing_is_sent() {
    let s = EchoServer::start().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    let m = machine().await;
    m.workspace(&s.url()).await;
    let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
    assert_eq!(fail(r).0, "ai.disabled");
    tokio::time::sleep(QUIET).await;
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_no_model_or_a_blank_first_model_is_model_missing() {
    let fx = ready(AiProvider::Anthropic).await;
    for models in [vec![], vec!["  ".to_owned()]] {
        update(fx.engine(), |s| s.ai.anthropic.models = models.clone()).unwrap();
        let r = fx.m.ai.ai_prepare(fx.engine(), ask(None, None, "hi")).await;
        assert_eq!(
            fail(r),
            (
                "ai.model_missing".into(),
                args(&[("provider", "anthropic")])
            ),
            "{models:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_a_missing_or_invalid_base_is_refused() {
    let m = machine().await;
    let s = EchoServer::start().await;
    m.workspace(&s.url()).await;
    m.enable(AiProvider::Gateway, "");
    let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
    assert_eq!(
        fail(r),
        (
            "ai.endpoint_missing".into(),
            args(&[("provider", "gateway")])
        )
    );
    for base in ["ht!tp://x", "ftp://h"] {
        m.enable(AiProvider::Anthropic, base);
        let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
        assert_eq!(
            fail(r),
            ("ai.endpoint_invalid".into(), args(&[("url", base)])),
            "{base}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_keyed_kinds_use_plain_http_only_to_loopback() {
    let m = machine().await;
    let s = EchoServer::start().await;
    m.workspace(&s.url()).await;
    for provider in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
    ] {
        m.enable(provider, "http://api.example.test");
        let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
        assert_eq!(
            fail(r),
            (
                "ai.endpoint_insecure".into(),
                args(&[("url", "http://api.example.test")])
            ),
            "{provider:?}"
        );
        for base in ["http://127.0.0.1:9", "http://localhost:9"] {
            m.enable(provider, base);
            let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
            assert!(r.is_ok(), "{provider:?} {base}: {r:?}");
        }
    }
    m.enable(AiProvider::Ollama, "http://10.0.0.5:11434");
    let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
    assert!(r.is_ok(), "{r:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_credential_wire_or_non_token_header_names_are_refused() {
    let m = machine().await;
    let s = EchoServer::start().await;
    m.workspace(&s.url()).await;
    m.enable(AiProvider::Gateway, "http://127.0.0.1:9");
    for name in [
        "Authorization",
        "x-api-key",
        "Cookie",
        "Proxy-Authorization",
        "anthropic-version",
        "a b",
    ] {
        update(&m.engine, |s| {
            s.ai.gateway.custom_headers = [(name.to_owned(), "x".to_owned())].into();
        })
        .unwrap();
        let r = m.ai.ai_prepare(&m.engine, ask(None, None, "hi")).await;
        assert_eq!(
            fail(r),
            ("ai.header_invalid".into(), args(&[("name", name)])),
            "{name}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_no_key_prepares_but_send_is_key_missing() {
    let s = EchoServer::start().await;
    let p = FakeProvider::start(FakeScript::default()).await;
    let m = machine().await;
    m.workspace(&s.url()).await;
    m.enable(AiProvider::Anthropic, &p.base_url());
    let preview =
        m.ai.ai_prepare(&m.engine, ask(None, None, "hi"))
            .await
            .unwrap();
    let sent = send(
        &m.ai,
        &m.engine,
        &preview.preview_id,
        CancellationToken::new(),
    )
    .await;
    assert_eq!(
        fail(sent.result),
        ("ai.key_missing".into(), args(&[("provider", "anthropic")]))
    );
    assert!(sent.events.is_empty(), "{:?}", sent.events);
    assert!(p.requests().is_empty());
}

// ---------------------------------------------------------------- AC-04

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_an_empty_key_is_key_missing_at_send() {
    let fx = ready(AiProvider::Anthropic).await;
    fx.m.set_key(AiProvider::Anthropic, "").await;
    let preview = fx.prepare("hi").await;
    fx.send(&preview.preview_id).await.refused("ai.key_missing");
    assert!(fx.p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_an_unavailable_store_is_key_missing_at_send() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, ai) = bare(dir.path(), limits(), Arc::new(UnavailableStore)).await;
    let p = FakeProvider::start(FakeScript::default()).await;
    anthropic_on(&engine, &p.base_url());
    let preview = ai.ai_prepare(&engine, ask(None, None, "hi")).await.unwrap();
    send(&ai, &engine, &preview.preview_id, CancellationToken::new())
        .await
        .refused("ai.key_missing");
    assert!(p.requests().is_empty());
}

// ---------------------------------------------------------------- AC-05

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_anthropic_sends_the_preview_and_streams_the_reply() {
    let fx = ready(AiProvider::Anthropic).await;
    let preview = fx.prepare("hi").await;
    let sent = fx.send(&preview.preview_id).await;
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "accept"), Some("text/event-stream"));
    assert_eq!(header(&got, "content-type"), Some("application/json"));
    assert_eq!(got.body, preview.body_text.as_bytes());
    let result = sent.done();
    assert_eq!(result.text, "Hello");
    assert_eq!(sent.events.len(), 3, "{:?}", sent.events);
    assert_eq!(sent.events[0], AiEvent::Delta { text: "Hel".into() });
    assert_eq!(sent.events[1], AiEvent::Delta { text: "lo".into() });
    assert!(sent.closed, "the channel stayed open");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_gateway_bearer_sends_the_anthropic_wire_with_routing_headers() {
    let fx = ready(AiProvider::Gateway).await;
    let (preview, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/messages")
    );
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-gw-1"));
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    assert_eq!(header(&got, "x-tenant"), Some("t1"));
    assert_eq!(got.body, preview.body_text.as_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_gateway_x_api_key_scheme_sends_the_key_as_x_api_key() {
    let fx = ready(AiProvider::Gateway).await;
    update(fx.engine(), |s| {
        s.ai.gateway.auth_scheme = AiAuthScheme::XApiKey
    })
    .unwrap();
    let (_, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    let got = only(&fx.p);
    assert_eq!(header(&got, "x-api-key"), Some(GW_KEY));
    assert_eq!(header(&got, "authorization"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_anthropic_custom_base_keeps_its_path_with_or_without_slash() {
    for tail in ["", "/"] {
        let s = FakeScript {
            prefix: "/gw".into(),
            ..script(AiProvider::Anthropic)
        };
        let fx = ready_at(AiProvider::Anthropic, s, tail).await;
        let (preview, _) = fx.round("hi").await;
        let got = only(&fx.p);
        assert_eq!(got.path, "/gw/v1/messages", "tail {tail:?}");
        assert_eq!(got.body, preview.body_text.as_bytes(), "tail {tail:?}");
        assert_eq!(header(&got, "x-api-key"), Some(ANT_KEY));
        assert_eq!(header(&got, "anthropic-version"), Some("2023-06-01"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_gateway_preview_shows_routing_headers_and_masks_the_key() {
    // Spec clarification: the masked gateway key header is `authorization: Bearer ***`.
    let fx = ready(AiProvider::Gateway).await;
    let preview = fx.prepare("hi").await;
    let headers = &preview.headers;
    assert!(
        headers.contains(&("X-Tenant".to_owned(), "t1".to_owned())),
        "{headers:?}"
    );
    assert!(
        headers.contains(&("authorization".to_owned(), "Bearer ***".to_owned())),
        "{headers:?}"
    );
    assert!(
        headers.iter().all(|(_, v)| !v.contains(GW_KEY)),
        "{headers:?}"
    );
    let (id, _) = fx
        .engine()
        .create_request(
            ParentRef::Collection(fx.shop.collection),
            "Tenant",
            None,
            RequestKind::Http,
        )
        .await
        .unwrap();
    let url = format!("{}/uuid?tenant=t1", fx.s.url());
    fx.engine()
        .edit_request(id, RequestEdit::Url(url))
        .await
        .unwrap();
    let preview =
        fx.m.ai
            .ai_prepare(fx.engine(), ask(Some(id), None, "hi"))
            .await
            .unwrap();
    assert!(
        preview.context_text.contains("tenant=t1"),
        "{}",
        preview.context_text
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_anthropic_without_base_targets_the_public_api() {
    let fx = ready(AiProvider::Anthropic).await;
    update(fx.engine(), |s| s.ai.anthropic.base_url = None).unwrap();
    let preview = fx.prepare("hi").await;
    assert_eq!(preview.endpoint, "https://api.anthropic.com/v1/messages");
}

// ---------------------------------------------------------------- AC-06

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_openai_sends_the_preview_with_a_bearer_key() {
    let fx = ready(AiProvider::OpenAi).await;
    let (preview, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/v1/chat/completions")
    );
    assert_eq!(header(&got, "authorization"), Some("Bearer sk-oa-1"));
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(got.body, preview.body_text.as_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_a_compatible_base_keeps_its_path() {
    let s = FakeScript {
        prefix: "/compat".into(),
        ..script(AiProvider::OpenAi)
    };
    let fx = ready_with(AiProvider::OpenAi, s).await;
    let (_, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    assert_eq!(only(&fx.p).path, "/compat/v1/chat/completions");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_openai_without_base_targets_the_public_api() {
    let fx = ready(AiProvider::OpenAi).await;
    update(fx.engine(), |s| s.ai.openai.base_url = None).unwrap();
    let preview = fx.prepare("hi").await;
    assert_eq!(
        preview.endpoint,
        "https://api.openai.com/v1/chat/completions"
    );
}

// ---------------------------------------------------------------- AC-07

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_ollama_sends_the_preview_without_a_key_and_joins_cut_lines() {
    let fx = ready(AiProvider::Ollama).await;
    let (preview, result) = fx.round("hi").await;
    assert_eq!(result.text, "Hello");
    let got = only(&fx.p);
    assert_eq!(
        (got.method.as_str(), got.path.as_str()),
        ("POST", "/api/chat")
    );
    assert_eq!(header(&got, "authorization"), None);
    assert_eq!(header(&got, "x-api-key"), None);
    assert_eq!(header(&got, "accept"), Some("application/x-ndjson"));
    assert_eq!(got.body, preview.body_text.as_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_a_line_over_one_mib_is_a_provider_error() {
    let s = FakeScript {
        deltas: vec!["x".repeat(AI_NDJSON_LINE_LIMIT + 1)],
        ..script(AiProvider::Ollama)
    };
    let fx = ready_with(AiProvider::Ollama, s).await;
    let preview = fx.prepare("hi").await;
    let (code, detail) = fx.send(&preview.preview_id).await.failed();
    assert_eq!(code, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("200"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_ollama_without_base_targets_the_local_default() {
    let fx = ready(AiProvider::Ollama).await;
    update(fx.engine(), |s| s.ai.ollama.base_url = None).unwrap();
    let preview = fx.prepare("hi").await;
    assert_eq!(preview.endpoint, "http://127.0.0.1:11434/api/chat");
}

// ---------------------------------------------------------------- AC-08

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_b_nothing_leaves_before_send_and_the_preview_is_what_is_sent() {
    let fx = ready(AiProvider::Anthropic).await;
    update(fx.engine(), |s| {
        s.ai.anthropic.models = vec!["m-1".into(), "m-2".into()];
    })
    .unwrap();
    let preview = fx.prepare("hi").await;
    tokio::time::sleep(QUIET).await;
    assert!(fx.p.requests().is_empty(), "prepare reached the provider");
    assert_eq!(preview.provider, AiProvider::Anthropic);
    assert_eq!(preview.model, "m-1");
    assert_eq!(preview.endpoint, format!("{}/v1/messages", fx.p.base_url()));
    assert!(
        (preview.headers).contains(&("x-api-key".to_owned(), "***".to_owned())),
        "{:?}",
        preview.headers
    );
    let json = serde_json::to_string(&preview).unwrap();
    assert!(!json.contains(ANT_KEY), "{json}");
    assert_eq!(preview.bytes, preview.body_text.len() as u64);
    fx.send(&preview.preview_id).await.done();
    assert_eq!(only(&fx.p).body, preview.body_text.as_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_a_preview_sends_once() {
    let fx = ready(AiProvider::Anthropic).await;
    let (preview, _) = fx.round("hi").await;
    fx.send(&preview.preview_id)
        .await
        .refused("ai.preview_expired");
    assert_eq!(fx.p.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_a_preview_expires_after_its_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let short = AiLimits {
        preview_ttl_ms: 100,
        ..limits()
    };
    let (engine, ai) = bare(dir.path(), short, Arc::new(MemoryStore::default())).await;
    let p = FakeProvider::start(FakeScript::default()).await;
    anthropic_on(&engine, &p.base_url());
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
    let preview = ai.ai_prepare(&engine, ask(None, None, "hi")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    send(&ai, &engine, &preview.preview_id, CancellationToken::new())
        .await
        .refused("ai.preview_expired");
    assert!(p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_changed_gateway_headers_or_scheme_expire_the_preview() {
    let fx = ready(AiProvider::Gateway).await;
    let preview = fx.prepare("hi").await;
    update(fx.engine(), |s| {
        (s.ai.gateway.custom_headers).insert("X-Tenant".into(), "t2".into());
    })
    .unwrap();
    fx.send(&preview.preview_id)
        .await
        .refused("ai.preview_expired");
    let preview = fx.prepare("hi").await;
    update(fx.engine(), |s| {
        s.ai.gateway.auth_scheme = AiAuthScheme::XApiKey
    })
    .unwrap();
    fx.send(&preview.preview_id)
        .await
        .refused("ai.preview_expired");
    assert!(fx.p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_changed_models_expire_the_preview() {
    let fx = ready(AiProvider::Anthropic).await;
    let preview = fx.prepare("hi").await;
    update(fx.engine(), |s| s.ai.anthropic.models = vec!["m-2".into()]).unwrap();
    fx.send(&preview.preview_id)
        .await
        .refused("ai.preview_expired");
    assert!(fx.p.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_e_seventeen_previews_drop_the_first() {
    let fx = ready(AiProvider::Anthropic).await;
    let mut ids = vec![];
    for i in 0..17 {
        ids.push(fx.prepare(&format!("q{i}")).await.preview_id);
    }
    fx.send(&ids[0]).await.refused("ai.preview_expired");
    assert_eq!(fx.send(&ids[16]).await.done().text, "Hello");
    assert_eq!(fx.p.requests().len(), 1);
}

// ---------------------------------------------------------------- AC-09

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_e_the_sent_body_holds_no_secret_and_the_key_only_its_header() {
    let fx = ready(AiProvider::Anthropic).await;
    let view = fx.m.send(fx.shop.post_json).await;
    let mut question = ask(Some(fx.shop.post_json), Some(view.snapshot_id), "hi");
    question.include_body = true;
    let preview = fx.m.ai.ai_prepare(fx.engine(), question).await.unwrap();
    fx.send(&preview.preview_id).await.done();
    let got = only(&fx.p);
    let body = String::from_utf8_lossy(&got.body);
    for secret in [TOKEN, QUERY_KEY, HEADER_KEY, PASSWORD, S_JWT, ANT_KEY] {
        assert!(!body.contains(secret), "{secret} in the sent body");
    }
    // `Captured.path` is the whole request target: path and query.
    assert!(!got.path.contains(ANT_KEY), "{}", got.path);
    let holding: Vec<&str> = (got.headers.iter())
        .filter(|(_, v)| v.contains(ANT_KEY))
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(holding, ["x-api-key"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_preview_headers_are_every_header_sent_in_wire_order() {
    let fx = ready(AiProvider::Gateway).await;
    let (preview, _) = fx.round("hi").await;
    let shown: Vec<(String, String)> = (preview.headers.iter())
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .collect();
    let sent: Vec<(String, String)> = (only(&fx.p).headers.into_iter())
        .map(|(k, v)| (k, v.replace(GW_KEY, "***")))
        .collect();
    assert_eq!(shown, sent);
    let names: Vec<&str> = shown.iter().map(|(k, _)| k.as_str()).collect();
    for transport in ["host", "user-agent", "content-length"] {
        assert!(names.contains(&transport), "{names:?}");
    }
    let length = preview.bytes.to_string();
    assert!(
        shown.contains(&("content-length".to_owned(), length)),
        "{shown:?}"
    );
}
