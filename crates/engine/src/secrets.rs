//! Secret variable values: the [`SecretStore`] trait, its stores, and the engine
//! calls that read and write secrets.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::{fs, io};

use age::DecryptError;
use age::secrecy::SecretString;
use keyring_core::{CredentialStore, Error as KeyringError};
use sendrook_model::{AiProvider, Id, Item, SecretScope, Variable, Workspace};
use tokio::runtime::Handle;

use crate::{Engine, EngineError, Session, config};

/// Failure of a secret store; never carries a secret value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("no secret store is available")]
    Unavailable,
    #[error("the secret store is locked")]
    Locked,
    #[error("wrong passphrase for the secret store")]
    BadPassphrase,
    #[error("secret store error: {0}")]
    Backend(String),
}

impl SecretError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unavailable => "secret.store_unavailable",
            Self::Locked => "secret.locked",
            Self::BadPassphrase => "secret.bad_passphrase",
            Self::Backend(_) => "secret.backend",
        }
    }
}

/// Where secret values live, keyed by [`secret_key`].
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError>;
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError>;
    fn delete(&self, key: &str) -> Result<(), SecretError>;
    /// Opens a passphrase-protected backend; stores without one ignore it.
    fn unlock(&self, _passphrase: &str) -> Result<(), SecretError> {
        Ok(())
    }
    /// Whether every secret this store holds lives in the workspace's own age file (or
    /// nowhere), so a locked or unavailable store has nothing outside the folder.
    fn in_workspace_only(&self) -> bool {
        false
    }
}

/// In-memory store for tests; counts its `get` calls.
#[derive(Default)]
pub struct MemoryStore {
    values: Mutex<HashMap<String, String>>,
    gets: AtomicUsize,
}

impl MemoryStore {
    /// How many times `get` ran.
    pub fn get_calls(&self) -> usize {
        self.gets.load(Ordering::Relaxed)
    }

    fn values(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.gets.fetch_add(1, Ordering::Relaxed);
        Ok(self.values().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.values().insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.values().remove(key);
        Ok(())
    }
}

/// A store that is never available (`SENDROOK_SECRET_STORE=none`).
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableStore;

impl SecretStore for UnavailableStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Unavailable)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable)
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable)
    }

    fn in_workspace_only(&self) -> bool {
        true
    }
}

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
                let identity = age::scrypt::Identity::new(passphrase.clone());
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

/// Keychain service name of every entry; the entry user is the [`secret_key`].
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

/// Default store of workspace `root` (no injected store): one [`FallbackStore`] per
/// root for the process, so an unlock lasts until exit.
fn default_store(root: &Path) -> Arc<dyn SecretStore> {
    static STORES: OnceLock<Mutex<HashMap<PathBuf, Arc<dyn SecretStore>>>> = OnceLock::new();
    let mut stores = STORES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    stores
        .entry(root.to_path_buf())
        .or_insert_with(|| {
            let os: Arc<dyn SecretStore> = match KeyringStore::new() {
                Ok(k) => Arc::new(k),
                Err(_) => Arc::new(UnavailableStore),
            };
            Arc::new(FallbackStore::new(os, root.join(".sendrook/secrets.age")))
        })
        .clone()
}

/// Store key of variable `var_key` in `scope` of workspace `workspace_id`:
/// `sendrook/<ws>/<env|collection|folder id or globals>/<key>`; machine secrets
/// (client certificate, proxy) are per host: `sendrook/app/<kind>/<host>`; an
/// assistant API key is per provider: `sendrook/app/ai/<provider>`.
pub fn secret_key(workspace_id: &Id, scope: &SecretScope, var_key: &str) -> String {
    match scope {
        SecretScope::Globals => format!("sendrook/{workspace_id}/globals/{var_key}"),
        SecretScope::Environment { id }
        | SecretScope::Collection { id }
        | SecretScope::Folder { id } => format!("sendrook/{workspace_id}/{id}/{var_key}"),
        SecretScope::ClientCert { host } => format!("sendrook/app/client_cert/{host}"),
        SecretScope::Proxy { host } => format!("sendrook/app/proxy/{host}"),
        SecretScope::Ai { provider } => format!("sendrook/app/ai/{}", provider.as_str()),
    }
}

/// Store keys of every secret row of `ws`: globals, collections, folders, environments.
pub(crate) fn workspace_secret_keys(ws: &Workspace) -> Vec<String> {
    fn rows(out: &mut Vec<String>, ws: &Workspace, scope: SecretScope, vars: &[Variable]) {
        out.extend(
            vars.iter()
                .filter(|v| v.secret)
                .map(|v| secret_key(&ws.id, &scope, &v.key)),
        );
    }
    fn items(out: &mut Vec<String>, ws: &Workspace, list: &[Item]) {
        for item in list {
            if let Item::Folder(f) = item {
                rows(out, ws, SecretScope::Folder { id: f.id }, &f.variables);
                items(out, ws, &f.items);
            }
        }
    }
    let mut out = vec![];
    rows(&mut out, ws, SecretScope::Globals, &ws.variables);
    for c in &ws.collections {
        rows(
            &mut out,
            ws,
            SecretScope::Collection { id: c.id },
            &c.variables,
        );
        items(&mut out, ws, &c.items);
    }
    for e in &ws.environments {
        rows(
            &mut out,
            ws,
            SecretScope::Environment { id: e.id },
            &e.variables,
        );
    }
    out
}

/// The store key of secret row `key` of `scope` in `s`: the row must exist with
/// `secret: true` (`secret.not_secret`); machine scopes have no rows.
fn checked_key(s: &Session, scope: &SecretScope, key: &str) -> Result<String, EngineError> {
    let ws = &s.workspace;
    let rows: &[Variable] = match scope {
        SecretScope::Globals => &ws.variables,
        SecretScope::Environment { id } => {
            &ws.environments
                .iter()
                .find(|e| e.id == *id)
                .ok_or_else(|| EngineError::EnvNotFound(id.to_string()))?
                .variables
        }
        SecretScope::Collection { id } | SecretScope::Folder { id } => {
            config::container_vars(ws, *id).ok_or(EngineError::NotFound(*id))?
        }
        SecretScope::ClientCert { .. } | SecretScope::Proxy { .. } | SecretScope::Ai { .. } => {
            return Ok(secret_key(&ws.id, scope, key));
        }
    };
    if !rows.iter().any(|v| v.key == key && v.secret) {
        return Err(EngineError::SecretNotSecret {
            key: key.to_owned(),
        });
    }
    Ok(secret_key(&ws.id, scope, key))
}

impl Engine {
    /// The secret store of the workspace at `root`: the injected one, else its default.
    pub(crate) fn secret_store(&self, root: &Path) -> Arc<dyn SecretStore> {
        match &self.shared.options.secret_store {
            Some(store) => store.clone(),
            None => default_store(root),
        }
    }

    /// Stores `value` for the secret variable `key` of `scope`; no workspace file is
    /// written, `vars_revision` is bumped and published.
    pub async fn secret_set(
        &self,
        scope: SecretScope,
        key: String,
        value: String,
    ) -> Result<(), EngineError> {
        let mut s = self.session().await?;
        let store_key = checked_key(&s, &scope, &key)?;
        let store = self.secret_store(&s.root);
        let (k, v) = (store_key.clone(), value.clone());
        self.blocking(move || store.set(&k, &v)).await??;
        let before = s.vars_revision;
        s.vars_revision += 1;
        s.secrets.stored(before, before + 1, store_key, value);
        self.publish_vars(&s);
        Ok(())
    }

    /// The stored value of the secret variable `key` of `scope`.
    pub async fn secret_reveal(
        &self,
        scope: SecretScope,
        key: String,
    ) -> Result<Option<String>, EngineError> {
        // AI keys are write-only from IPC: only their saved / not saved state is ever read.
        if matches!(scope, SecretScope::Ai { .. }) {
            return Err(EngineError::SecretNotSecret { key });
        }
        let (store, store_key) = {
            let s = self.session().await?;
            (self.secret_store(&s.root), checked_key(&s, &scope, &key)?)
        };
        Ok(self.blocking(move || store.get(&store_key)).await??)
    }

    /// Whether a non-empty API key is saved for `provider`; never the key itself.
    /// Ollama takes no key (`false`); a store that cannot be read counts as no key.
    pub async fn ai_key_state(&self, provider: AiProvider) -> Result<bool, EngineError> {
        let (store, key) = {
            let s = self.session().await?;
            let key = secret_key(&s.workspace.id, &SecretScope::Ai { provider }, "api_key");
            (self.secret_store(&s.root), key)
        };
        if !provider.needs_key() {
            return Ok(false);
        }
        let value = self.blocking(move || store.get(&key)).await?;
        Ok(matches!(value, Ok(Some(v)) if !v.is_empty()))
    }

    /// Opens the age file store of the workspace with `passphrase`.
    pub async fn secret_unlock(&self, passphrase: String) -> Result<(), EngineError> {
        let store = self.secret_store(&self.session().await?.root);
        Ok(self.blocking(move || store.unlock(&passphrase)).await??)
    }

    /// Sync wrapper over [`Engine::secret_unlock`] (CLI); refuses to run inside an
    /// async runtime.
    pub fn secret_unlock_blocking(&self, passphrase: String) -> Result<(), EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.secret_unlock(passphrase))
    }
}
