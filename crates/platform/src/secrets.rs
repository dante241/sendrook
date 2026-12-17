//! Secret stores of the OS: the keychain, the age file fallback, the per-root
//! stores the composition roots hand to the engine, and the
//! `SENDROOK_SECRET_STORE` mode table.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::{fs, io};

use age::DecryptError;
use age::secrecy::SecretString;
use keyring_core::{CredentialStore, Error as KeyringError};
use sendrook_storage::{OneStore, SecretError, SecretStore, SecretStores, UnavailableStore};

#[cfg(test)]
mod tests;

/// Highest scrypt log2(N) accepted when opening a secrets file; files are written
/// with the device's ~1 s factor (about 17–20), which sits below this. 22 with r = 8
/// needs about 4 GiB, so a foreign file cannot drive the app out of memory.
const MAX_SCRYPT_WORK_FACTOR: u8 = 22;

/// Secrets in an age file encrypted with a passphrase (scrypt); the plaintext is a
/// JSON object of key → value and never touches the disk.
pub struct AgeFileStore {
    path: PathBuf,
    passphrase: SecretString,
    values: Mutex<BTreeMap<String, String>>,
}

impl AgeFileStore {
    /// Reads `path` with `passphrase`; a missing file is an empty store, created on
    /// the first write.
    pub fn open(path: &Path, passphrase: &str) -> Result<Self, SecretError> {
        let passphrase = SecretString::from(passphrase.to_owned());
        let values = match fs::read(path) {
            Ok(bytes) => {
                let mut identity = age::scrypt::Identity::new(passphrase.clone());
                // age's default ceiling is "this device's ~1 s factor + 4", measured at
                // open time; under heavy load that measurement drops and the user's own
                // file is refused as excessive work. A fixed ceiling keeps the cost of a
                // hostile file bounded without depending on current load.
                identity.set_max_work_factor(MAX_SCRYPT_WORK_FACTOR);
                let plain = age::decrypt(&identity, &bytes).map_err(|e| match e {
                    DecryptError::DecryptionFailed
                    | DecryptError::KeyDecryptionFailed
                    | DecryptError::NoMatchingKeys => SecretError::BadPassphrase,
                    e => SecretError::Backend(format!("secrets file: {e}")),
                })?;
                serde_json::from_slice(&plain)
                    .map_err(|_| SecretError::Backend("secrets file: bad content".to_owned()))?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(SecretError::Backend(format!("secrets file: {e}"))),
        };
        Ok(AgeFileStore {
            path: path.to_path_buf(),
            passphrase,
            values: Mutex::new(values),
        })
    }

    fn values(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Applies `f` and rewrites the file (temp file + rename) when it changed anything.
    fn update(&self, f: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<(), SecretError> {
        let backend =
            |e: &dyn std::fmt::Display| SecretError::Backend(format!("secrets file: {e}"));
        let mut values = self.values();
        let mut next = values.clone();
        f(&mut next);
        if next == *values {
            return Ok(());
        }
        let plain = serde_json::to_vec(&next).map_err(|e| backend(&e))?;
        let recipient = age::scrypt::Recipient::new(self.passphrase.clone());
        let bytes = age::encrypt(&recipient, &plain).map_err(|e| backend(&e))?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| backend(&e))?;
        }
        let tmp = self.path.with_extension("age.tmp");
        fs::write(&tmp, bytes).map_err(|e| backend(&e))?;
        fs::rename(&tmp, &self.path).map_err(|e| backend(&e))?;
        *values = next;
        Ok(())
    }
}

impl SecretStore for AgeFileStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self.values().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.update(|m| {
            m.insert(key.to_owned(), value.to_owned());
        })
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.update(|m| {
            m.remove(key);
        })
    }

    fn in_workspace_only(&self) -> bool {
        true
    }
}

/// The OS store, else (OS store [`SecretError::Unavailable`]) the age file at
/// `age_path`, [`SecretError::Locked`] until [`SecretStore::unlock`].
pub struct FallbackStore {
    os: Arc<dyn SecretStore>,
    age_path: PathBuf,
    age: Mutex<Option<AgeFileStore>>,
}

impl FallbackStore {
    pub fn new(os: Arc<dyn SecretStore>, age_path: PathBuf) -> Self {
        FallbackStore {
            os,
            age_path,
            age: Mutex::new(None),
        }
    }

    /// `f` on the OS store; on the unlocked age file when the OS store is unavailable.
    fn with<T>(
        &self,
        f: impl Fn(&dyn SecretStore) -> Result<T, SecretError>,
    ) -> Result<T, SecretError> {
        match f(self.os.as_ref()) {
            Err(SecretError::Unavailable) => {
                let age = self.age.lock().unwrap_or_else(PoisonError::into_inner);
                f(age.as_ref().ok_or(SecretError::Locked)?)
            }
            r => r,
        }
    }
}

impl SecretStore for FallbackStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.with(|s| s.get(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.with(|s| s.set(key, value))
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.with(|s| s.delete(key))
    }

    fn unlock(&self, passphrase: &str) -> Result<(), SecretError> {
        let store = AgeFileStore::open(&self.age_path, passphrase)?;
        *self.age.lock().unwrap_or_else(PoisonError::into_inner) = Some(store);
        Ok(())
    }

    /// Only when there is no OS store at all: a keychain that fails for now still
    /// holds its secrets.
    fn in_workspace_only(&self) -> bool {
        self.os.in_workspace_only()
    }
}

/// Keychain service name of every entry; the entry user is the
/// [`secret_key`](sendrook_storage::secret_key).
const KEYRING_SERVICE: &str = "sendrook";

/// The OS keychain (service `sendrook`): macOS Keychain, Windows Credential
/// Manager, Linux Secret Service. Never the process-global keyring-core store.
pub struct KeyringStore {
    store: Arc<CredentialStore>,
}

impl KeyringStore {
    pub fn new() -> Result<Self, SecretError> {
        Ok(KeyringStore { store: os_store()? })
    }

    fn entry(&self, key: &str) -> Result<keyring_core::Entry, SecretError> {
        self.store
            .build(KEYRING_SERVICE, key, None)
            .map_err(keyring_error)
    }
}

#[cfg(target_os = "macos")]
fn os_store() -> Result<Arc<CredentialStore>, SecretError> {
    let store: Arc<CredentialStore> =
        apple_native_keyring_store::keychain::Store::new().map_err(keyring_error)?;
    Ok(store)
}

#[cfg(windows)]
fn os_store() -> Result<Arc<CredentialStore>, SecretError> {
    let store: Arc<CredentialStore> =
        windows_native_keyring_store::Store::new().map_err(keyring_error)?;
    Ok(store)
}

#[cfg(target_os = "linux")]
fn os_store() -> Result<Arc<CredentialStore>, SecretError> {
    let store: Arc<CredentialStore> =
        zbus_secret_service_keyring_store::Store::new().map_err(keyring_error)?;
    Ok(store)
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn os_store() -> Result<Arc<CredentialStore>, SecretError> {
    Err(SecretError::Unavailable)
}

/// No keychain to reach → [`SecretError::Unavailable`] (falls back to the age file);
/// the rest carry only the kind, never stored bytes.
fn keyring_error(e: KeyringError) -> SecretError {
    match e {
        KeyringError::NoStorageAccess(_)
        | KeyringError::PlatformFailure(_)
        | KeyringError::NoDefaultStore => SecretError::Unavailable,
        KeyringError::BadEncoding(_) | KeyringError::BadDataFormat(..) => {
            SecretError::Backend("keychain: bad stored data".to_owned())
        }
        KeyringError::TooLong(..) => SecretError::Backend("keychain: value too long".to_owned()),
        _ => SecretError::Backend("keychain: unexpected error".to_owned()),
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        match self.entry(key)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(e) => Err(keyring_error(e)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.entry(key)?.set_password(value).map_err(keyring_error)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(e) => Err(keyring_error(e)),
        }
    }
}

/// The keychain the stores fall back from: [`keychain`] in the app and the CLI,
/// a fake store in tests.
type OsStore = Arc<dyn Fn() -> Arc<dyn SecretStore> + Send + Sync>;

/// The OS keychain, or a store that is never available when there is none.
pub fn keychain() -> Arc<dyn SecretStore> {
    match KeyringStore::new() {
        Ok(k) => Arc::new(k),
        Err(_) => Arc::new(UnavailableStore),
    }
}

/// One [`FallbackStore`] per workspace root (the keychain, else
/// `<root>/.sendrook/secrets.age`), kept for the life of the instance so an unlock
/// lasts until it is dropped.
pub struct PlatformSecretStores {
    os: OsStore,
    stores: Mutex<HashMap<PathBuf, Arc<dyn SecretStore>>>,
}

impl PlatformSecretStores {
    /// Stores over the OS keychain ([`keychain`]).
    pub fn new() -> PlatformSecretStores {
        PlatformSecretStores::with_os(Arc::new(keychain))
    }

    fn with_os(os: OsStore) -> PlatformSecretStores {
        PlatformSecretStores {
            os,
            stores: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for PlatformSecretStores {
    fn default() -> Self {
        PlatformSecretStores::new()
    }
}

impl SecretStores for PlatformSecretStores {
    fn for_root(&self, root: &Path) -> Arc<dyn SecretStore> {
        let mut stores = self.stores.lock().unwrap_or_else(PoisonError::into_inner);
        stores
            .entry(root.to_path_buf())
            .or_insert_with(|| {
                Arc::new(FallbackStore::new(
                    (self.os)(),
                    root.join(".sendrook").join("secrets.age"),
                ))
            })
            .clone()
    }
}

/// Secret stores of a CLI run in `mode` (`SENDROOK_SECRET_STORE`): `none` → none
/// available; `file` → the age file the passphrase unlocks, none without one; `os`
/// or unset → the keychain `os` alone without a passphrase (a missing keychain reads
/// as unavailable, never as locked: nothing could unlock the age file), else the
/// keychain with the age file fallback.
pub fn stores_for_mode(
    mode: &str,
    passphrase: Option<String>,
    os: Arc<dyn Fn() -> Arc<dyn SecretStore> + Send + Sync>,
) -> Arc<dyn SecretStores> {
    match (mode, passphrase) {
        ("none", _) | ("file", None) => Arc::new(OneStore(Arc::new(UnavailableStore))),
        ("file", Some(_)) => Arc::new(PlatformSecretStores::with_os(Arc::new(|| {
            Arc::new(UnavailableStore)
        }))),
        (_, None) => Arc::new(OneStore(os())),
        _ => Arc::new(PlatformSecretStores::with_os(os)),
    }
}
