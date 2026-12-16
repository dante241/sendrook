//! Assistant API keys in the secret store: `SecretScope::Ai {provider}` store keys,
//! `secret_set` and `AiService::ai_key_state`.
//!
//! Clause map:
//! - AC-01.c: `secret_key` of `SecretScope::Ai {provider}` = `sendrook/app/ai/<provider>`,
//!   whatever the workspace id and variable key
//! - AC-04.a: `secret_set(Ai{Gateway}, "api_key", "sk-gw-1")` stores
//!   `sendrook/app/ai/gateway`; anthropic and openai likewise
//! - AC-04.b: neither `settings.json` nor any file under W holds the key
//! - AC-04.c: `ai_key_state` Gateway true, OpenAi false (none saved), Ollama false
//! - AC-04.d: an empty key → `ai_key_state` false
//! - AC-04.e: no workspace → `secret_set(Ai…)` and `ai_key_state` fail `engine.no_workspace`
//! - AC-04.f: an unavailable store → `ai_key_state` `Ok(false)`
//! - AC-04.a (write-only key): `secret_reveal(Ai…)` is refused

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{AiGateway, AiProvider, Id, SecretScope, WorkspaceTemplate};
use sendrook_storage::{MemoryStore, SecretStore, UnavailableStore, secret_key};
use tempfile::TempDir;

const GW_KEY: &str = "sk-gw-1";
const ANT_KEY: &str = "sk-ant-1";
const OA_KEY: &str = "sk-oa-1";

/// Machine E with workspace W (`<tmp>/w`) open, settings at `<tmp>/cfg/settings.json`.
struct Fx {
    tmp: TempDir,
    engine: Engine,
}

impl Fx {
    fn w(&self) -> PathBuf {
        self.tmp.path().join("w")
    }

    fn settings_json(&self) -> PathBuf {
        self.tmp.path().join("cfg").join("settings.json")
    }
}

fn options(tmp: &TempDir, store: Arc<dyn SecretStore>) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
        settings_path: Some(tmp.path().join("cfg").join("settings.json")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

async fn open(store: Arc<dyn SecretStore>) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let engine = Engine::with_shared(EngineShared::new(options(&tmp, store)).unwrap());
    engine
        .create_workspace(&tmp.path().join("w"), "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    Fx { tmp, engine }
}

fn ai(provider: AiProvider) -> SecretScope {
    SecretScope::Ai { provider }
}

/// [`AiService::ai_key_state`] of `provider` on `engine`.
async fn key_state(engine: &Engine, provider: AiProvider) -> Result<bool, EngineError> {
    AiService::new(AiLimits::default())
        .ai_key_state(engine, provider)
        .await
}

async fn set_key(fx: &Fx, provider: AiProvider, value: &str) {
    fx.engine
        .secret_set(ai(provider), "api_key".into(), value.into())
        .await
        .unwrap();
}

/// Turns the gateway on with base `https://gw.example`, so `settings.json` is written.
fn enable_gateway(engine: &Engine) {
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.ai.provider = Some(AiProvider::Gateway);
    settings.ai.gateway = AiGateway {
        base_url: "https://gw.example".into(),
        models: vec!["m-1".into()],
        ..AiGateway::default()
    };
    engine
        .set_user_settings_checked(settings, snapshot.revision)
        .unwrap();
}

/// Files under `dir` (recursive) whose bytes contain `needle`.
fn files_with(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files_with(&path, needle));
        } else if std::fs::read(&path)
            .unwrap()
            .windows(needle.len())
            .any(|w| w == needle.as_bytes())
        {
            out.push(path);
        }
    }
    out
}

// ---- AC-01.c ----

#[test]
fn ac01_c_ai_store_key_is_the_machine_key_of_the_provider() {
    let (a, b) = (Id::new(), Id::new());
    for (provider, name) in [
        (AiProvider::Gateway, "gateway"),
        (AiProvider::Anthropic, "anthropic"),
        (AiProvider::OpenAi, "openai"),
    ] {
        let expected = format!("sendrook/app/ai/{name}");
        assert_eq!(secret_key(&a, &ai(provider), "api_key"), expected);
        assert_eq!(secret_key(&b, &ai(provider), "other"), expected);
    }
    assert_eq!(
        secret_key(&a, &ai(AiProvider::Anthropic), "api_key"),
        "sendrook/app/ai/anthropic"
    );
}

// ---- AC-04.a, AC-04.b ----

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_secret_set_stores_each_provider_key_under_its_machine_key() {
    let store = Arc::new(MemoryStore::default());
    let fx = open(store.clone()).await;
    set_key(&fx, AiProvider::Gateway, GW_KEY).await;
    set_key(&fx, AiProvider::Anthropic, ANT_KEY).await;
    set_key(&fx, AiProvider::OpenAi, OA_KEY).await;
    for (key, value) in [
        ("sendrook/app/ai/gateway", GW_KEY),
        ("sendrook/app/ai/anthropic", ANT_KEY),
        ("sendrook/app/ai/openai", OA_KEY),
    ] {
        assert_eq!(store.get(key).unwrap().as_deref(), Some(value), "{key}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_the_key_is_in_no_settings_or_workspace_file() {
    let fx = open(Arc::new(MemoryStore::default())).await;
    enable_gateway(&fx.engine);
    set_key(&fx, AiProvider::Gateway, GW_KEY).await;
    let settings = fx.settings_json();
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(
        text.contains("gw.example"),
        "settings.json not written: {text}"
    );
    assert!(
        !text.contains(GW_KEY),
        "settings.json holds the key: {text}"
    );
    let leaks = files_with(&fx.w(), GW_KEY);
    assert!(leaks.is_empty(), "files under W hold the key: {leaks:?}");
}

// ---- AC-04.c, AC-04.d ----

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_key_state_is_true_only_for_a_saved_key() {
    let fx = open(Arc::new(MemoryStore::default())).await;
    set_key(&fx, AiProvider::Gateway, GW_KEY).await;
    assert!(key_state(&fx.engine, AiProvider::Gateway).await.unwrap());
    assert!(!key_state(&fx.engine, AiProvider::OpenAi).await.unwrap());
    assert!(!key_state(&fx.engine, AiProvider::Ollama).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_an_empty_key_reads_as_no_key() {
    let fx = open(Arc::new(MemoryStore::default())).await;
    set_key(&fx, AiProvider::Anthropic, ANT_KEY).await;
    assert!(key_state(&fx.engine, AiProvider::Anthropic).await.unwrap());
    set_key(&fx, AiProvider::Anthropic, "").await;
    assert!(!key_state(&fx.engine, AiProvider::Anthropic).await.unwrap());
    set_key(&fx, AiProvider::Gateway, "").await;
    assert!(!key_state(&fx.engine, AiProvider::Gateway).await.unwrap());
}

// ---- AC-04.e ----

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_without_a_workspace_set_and_state_fail_no_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let engine = Engine::with_shared(EngineShared::new(options(&tmp, store.clone())).unwrap());
    let set = engine
        .secret_set(ai(AiProvider::Gateway), "api_key".into(), GW_KEY.into())
        .await
        .unwrap_err();
    assert_eq!(set.code(), "engine.no_workspace");
    assert_eq!(store.get("sendrook/app/ai/gateway").unwrap(), None);
    let state = key_state(&engine, AiProvider::Gateway).await.unwrap_err();
    assert_eq!(state.code(), "engine.no_workspace");
}

// ---- AC-04.f ----

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_an_unavailable_store_reads_as_no_key() {
    let fx = open(Arc::new(UnavailableStore)).await;
    for provider in [
        AiProvider::Gateway,
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        assert!(
            !key_state(&fx.engine, provider).await.unwrap(),
            "{provider:?}"
        );
    }
}

// ---- AC-04: the key is write-only ----

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_secret_reveal_refuses_the_ai_key() {
    let fx = open(Arc::new(MemoryStore::default())).await;
    set_key(&fx, AiProvider::Anthropic, "sk-ant-9").await;
    let err = fx
        .engine
        .secret_reveal(ai(AiProvider::Anthropic), "api_key".into())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "secret.not_secret");
    assert!(!err.to_string().contains("sk-ant-9"), "{err}");
}
