//! Clause-named architecture acceptance checks, black-box through the public API: the
//! storage and platform paths, secret stores injected by the caller, per-engine undo and
//! id counters, protocol capabilities and the protocol registry (workspace `arch` of
//! `support.rs`).
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12r::`.
//!
//! | Tests | Invariant |
//! |---|---|
//! | `ac02_e_*` | storage and platform export the contract paths |
//! | `ac02_f_*` | a secret store injected by the caller receives the global secret |
//! | `ac02_g_*` | an unavailable injected store fails with `store_unavailable` |
//! | `ac04_c_*` | two sessions of one shared engine get distinct undo ids |
//! | `ac04_d_*` | id counters increase strictly |
//! | `ac06_a_*` | request-kind capabilities |
//! | `ac06_b_*` | protocol registry lookup and replacement |
//! | `ac06_f_*` | an empty registry refuses protocol sessions |
//!
//! The crate-graph and source-scan sides of these rules live in `layering m12r::`; the
//! full MQTT behaviour is the `m8b::` suite run over `sendrook_platform::protocols::registry()`.

mod support;

use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, mpsc};
use sendrook_model::protocol_api::{Protocol, ProtocolRegistry};
use sendrook_model::{Id, MonotonicIds, RequestKind, SecretScope, SendContext};
use sendrook_platform::protocols::registry;
use sendrook_platform::secrets::{
    AgeFileStore, FallbackStore, KeyringStore, PlatformSecretStores, keychain, stores_for_mode,
};
use sendrook_platform::shell::ShellPath;
use sendrook_proto_mqtt::MqttProtocol;
use sendrook_storage::{
    CookieFiles, DataDirFs, DirCookieFiles, HistoryStore, MemoryStore, MoveStep, OneStore,
    SecretError, SecretStore, SecretStores, UnavailableStore, secret_key,
};

use support::{arch, engine_on, open, shared};

// ---------------------------------------------------------------- engine holds no implementation parts

fn named<T: ?Sized>() -> &'static str {
    std::any::type_name::<T>()
}

#[test]
fn ac02_e_storage_and_platform_export_the_contract_paths() {
    for name in [
        named::<dyn SecretStore>(),
        named::<dyn SecretStores>(),
        named::<dyn HistoryStore>(),
        named::<dyn CookieFiles>(),
        named::<dyn DataDirFs>(),
        named::<MoveStep>(),
        named::<SecretError>(),
        named::<KeyringStore>(),
        named::<AgeFileStore>(),
        named::<FallbackStore>(),
        named::<PlatformSecretStores>(),
    ] {
        assert!(!name.is_empty());
    }

    let ws = Id::new();
    assert_eq!(
        secret_key(&ws, &SecretScope::Globals, "token"),
        format!("sendrook/{ws}/globals/token")
    );

    let memory = Arc::new(MemoryStore::default());
    let one = OneStore(memory.clone() as Arc<dyn SecretStore>);
    let dir = tempfile::tempdir().unwrap();
    one.for_root(dir.path()).set("k", "v").unwrap();
    assert_eq!(memory.get("k").unwrap().as_deref(), Some("v"));
    assert_eq!(
        UnavailableStore.get("k").unwrap_err().code(),
        "secret.store_unavailable"
    );

    // Mode `none` never asks the injected OS store, so the keychain is not touched.
    let os: Arc<dyn Fn() -> Arc<dyn SecretStore> + Send + Sync> = Arc::new(keychain);
    let none = stores_for_mode("none", None, os);
    assert_eq!(
        none.for_root(dir.path()).get("k").unwrap_err().code(),
        "secret.store_unavailable"
    );

    let jars: Box<dyn CookieFiles> = Box::new(DirCookieFiles::new(dir.path().join("jars")));
    assert_eq!(jars.load(Id::new()), None);

    assert!(registry().get(RequestKind::Mqtt).is_some());
    let _shell: Arc<ShellPath> = ShellPath::new();
}

#[tokio::test]
async fn ac02_f_injected_memory_store_receives_the_global_secret() {
    let memory = Arc::new(MemoryStore::default());
    let stores = Arc::new(OneStore(memory.clone() as Arc<dyn SecretStore>));
    let (engine, a) = engine_on(stores, ProtocolRegistry::default()).await;
    engine
        .secret_set(SecretScope::Globals, "token".into(), "t0k-42".into())
        .await
        .unwrap();
    assert_eq!(
        memory
            .get(&format!("sendrook/{}/globals/token", a.ws))
            .unwrap()
            .as_deref(),
        Some("t0k-42")
    );
}

#[tokio::test]
async fn ac02_g_unavailable_store_fails_with_store_unavailable() {
    let stores = Arc::new(OneStore(Arc::new(UnavailableStore)));
    let (engine, _a) = engine_on(stores, ProtocolRegistry::default()).await;
    let err = engine
        .secret_set(SecretScope::Globals, "token".into(), "t0k-42".into())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "secret.store_unavailable");
}

// ---------------------------------------------------------------- per-engine undo and id counters

#[tokio::test]
async fn ac04_c_two_sessions_of_one_shared_engine_get_distinct_undo_ids() {
    let shared = shared(
        sendrook_test_support::memory_stores(),
        ProtocolRegistry::default(),
    );
    let (first, second) = (
        Engine::with_shared(shared.clone()),
        Engine::with_shared(shared),
    );
    let (a, b) = (arch(), arch());
    open(&first, a.dir.path()).await;
    open(&second, b.dir.path()).await;
    let undo_a = first.delete_items(&[a.ping]).await.unwrap().undo;
    let undo_b = second.delete_items(&[b.ping]).await.unwrap().undo;
    assert_ne!(undo_a, undo_b);
}

#[test]
fn ac04_d_monotonic_ids_strictly_increase() {
    let ids = MonotonicIds::default();
    let seq: Vec<Id> = (0..1000).map(|_| ids.next()).collect();
    for pair in seq.windows(2) {
        assert!(pair[0] < pair[1], "{} !< {}", pair[0], pair[1]);
    }
}

// ---------------------------------------------------------------- protocols through the registry

#[test]
fn ac06_a_kind_capabilities() {
    assert!(RequestKind::Sse.capabilities().receive_only);
    assert!(RequestKind::Http.capabilities().one_shot_send);
    assert!(!RequestKind::Mqtt.capabilities().one_shot_send);
    assert!(RequestKind::Mqtt.capabilities().live_session);
}

#[test]
fn ac06_b_registry_holds_one_protocol_per_kind_last_wins() {
    let mut reg = ProtocolRegistry::default();
    assert!(reg.get(RequestKind::Mqtt).is_none());

    let first: Arc<dyn Protocol> = Arc::new(MqttProtocol::default());
    assert_eq!(first.kind(), RequestKind::Mqtt);
    reg.register(first.clone());
    assert!(Arc::ptr_eq(reg.get(RequestKind::Mqtt).unwrap(), &first));

    let second: Arc<dyn Protocol> = Arc::new(MqttProtocol::default());
    reg.register(second.clone());
    let got = reg.get(RequestKind::Mqtt).unwrap();
    assert!(Arc::ptr_eq(got, &second), "the later registration wins");
    assert!(!Arc::ptr_eq(got, &first));
    // The registry holds the only other reference to `second`; `first` was dropped.
    assert_eq!(Arc::strong_count(&first), 1, "the replaced entry is gone");
    assert_eq!(Arc::strong_count(&second), 2, "one entry for the kind");
    assert!(reg.get(RequestKind::Http).is_none());
}

async fn open_code(engine: &Engine, id: Id) -> Option<&'static str> {
    let (tx, _rx) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let opened = engine
        .open_session("m12r", id, SendContext::default(), tx, cancel.clone())
        .await;
    cancel.cancel();
    opened.err().map(|e| e.code())
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_empty_registry_refuses_mqtt() {
    let (engine, a) = engine_on(
        sendrook_test_support::memory_stores(),
        ProtocolRegistry::default(),
    )
    .await;
    assert_eq!(
        open_code(&engine, a.sensors).await,
        Some("send.kind_unsupported")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_platform_registry_accepts_mqtt() {
    let (engine, a) = engine_on(sendrook_test_support::memory_stores(), registry()).await;
    assert_ne!(
        open_code(&engine, a.sensors).await,
        Some("send.kind_unsupported")
    );
}
