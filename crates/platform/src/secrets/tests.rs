//! Behaviour of the age file and fallback stores, the per-root platform stores and
//! the secret store modes, with an injected keychain so no test reaches the OS store.

// Exercises `AgeFileStore::open(&Path, &str)`, `FallbackStore::new(Arc<dyn SecretStore>, PathBuf)`,
// `PlatformSecretStores::new()`, `SecretStores::for_root` and
// `stores_for_mode(&str, Option<String>, Arc<dyn Fn() -> Arc<dyn SecretStore> + Send + Sync>)`.

use std::path::Path;
use std::sync::Arc;

use sendrook_storage::{MemoryStore, SecretStore, SecretStores, UnavailableStore};

use crate::secrets::{
    AgeFileStore, FallbackStore, KeyringStore, PlatformSecretStores, keychain, stores_for_mode,
};

fn age_file(root: &Path) -> std::path::PathBuf {
    root.join(".sendrook").join("secrets.age")
}

fn read_code(store: &dyn SecretStore, key: &str) -> Option<&'static str> {
    store.get(key).err().map(|e| e.code())
}

#[test]
fn platform_exposes_the_store_types_and_keychain() {
    let _ = std::any::type_name::<KeyringStore>();
    let _ = keychain;
}

#[test]
fn age_file_store_opens_empty_round_trips_and_rejects_a_wrong_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let path = age_file(dir.path());

    let store = AgeFileStore::open(&path, "pw").expect("a missing file opens");
    assert_eq!(store.get("k").expect("read"), None);
    store.set("k", "v").expect("write");

    let reopened = AgeFileStore::open(&path, "pw").expect("same passphrase");
    assert_eq!(reopened.get("k").expect("read"), Some("v".to_owned()));

    assert_eq!(
        AgeFileStore::open(&path, "wrong").err().map(|e| e.code()),
        Some("secret.bad_passphrase")
    );
}

#[test]
fn fallback_store_is_locked_until_unlock_then_uses_the_age_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = age_file(dir.path());
    let store = FallbackStore::new(Arc::new(UnavailableStore), path.clone());

    assert_eq!(read_code(&store, "k"), Some("secret.locked"));

    store.unlock("pw").expect("unlock");
    store.set("k", "v").expect("write");
    assert_eq!(store.get("k").expect("read"), Some("v".to_owned()));

    let file = AgeFileStore::open(&path, "pw").expect("the age file");
    assert_eq!(file.get("k").expect("read"), Some("v".to_owned()));
}

#[test]
fn platform_secret_stores_keep_one_store_per_root_per_instance() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let stores = PlatformSecretStores::new();

    assert!(Arc::ptr_eq(
        &stores.for_root(a.path()),
        &stores.for_root(a.path())
    ));
    assert!(!Arc::ptr_eq(
        &stores.for_root(a.path()),
        &stores.for_root(b.path())
    ));

    let other = PlatformSecretStores::new();
    assert!(!Arc::ptr_eq(
        &stores.for_root(a.path()),
        &other.for_root(a.path())
    ));
}

fn memory_keychain() -> Arc<dyn SecretStore> {
    Arc::new(MemoryStore::default())
}

fn unavailable_keychain() -> Arc<dyn SecretStore> {
    Arc::new(UnavailableStore)
}

#[test]
fn file_mode_with_a_passphrase_writes_the_root_age_file() {
    let root = tempfile::tempdir().unwrap();
    let stores = stores_for_mode("file", Some("pw".into()), Arc::new(memory_keychain));
    let store = stores.for_root(root.path());

    store.unlock("pw").expect("unlock");
    store.set("k", "v").expect("write");

    let file = AgeFileStore::open(&age_file(root.path()), "pw").expect("the root age file");
    assert_eq!(file.get("k").expect("read"), Some("v".to_owned()));
}

#[test]
fn file_mode_without_a_passphrase_and_none_mode_read_unavailable() {
    let root = tempfile::tempdir().unwrap();
    for (mode, passphrase) in [("file", None), ("none", None), ("none", Some("pw"))] {
        let stores = stores_for_mode(mode, passphrase.map(Into::into), Arc::new(memory_keychain));
        assert_eq!(
            read_code(stores.for_root(root.path()).as_ref(), "k"),
            Some("secret.store_unavailable"),
            "mode {mode:?}, passphrase {passphrase:?}"
        );
    }
}

#[test]
fn os_mode_without_keychain_or_passphrase_reads_unavailable_not_locked() {
    let root = tempfile::tempdir().unwrap();
    for mode in ["os", ""] {
        let stores = stores_for_mode(mode, None, Arc::new(unavailable_keychain));
        assert_eq!(
            read_code(stores.for_root(root.path()).as_ref(), "k"),
            Some("secret.store_unavailable"),
            "mode {mode:?}"
        );
    }
}
