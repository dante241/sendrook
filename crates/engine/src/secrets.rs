//! Secret variable values: the [`SecretStore`] trait, its stores, and the engine
//! calls that read and write secrets (D5).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use sendrook_model::{Id, RequestDraft, SecretScope, TemplateField};

use crate::{Engine, EngineError, not_implemented};

/// Failure of a secret store; never carries a secret value (AR-72).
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
}

fn store_not_implemented() -> SecretError {
    SecretError::Backend("not implemented".to_owned())
}

/// Secrets in an age file encrypted with a passphrase.
pub struct AgeFileStore {
    _private: (),
}

impl AgeFileStore {
    pub fn open(_path: &Path, _passphrase: &str) -> Result<Self, SecretError> {
        Err(store_not_implemented())
    }
}

impl SecretStore for AgeFileStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(store_not_implemented())
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }
}

/// The OS store, else the age file at `age_path` once unlocked.
pub struct FallbackStore {
    _os: Arc<dyn SecretStore>,
    _age_path: PathBuf,
}

impl FallbackStore {
    pub fn new(os: Arc<dyn SecretStore>, age_path: PathBuf) -> Self {
        FallbackStore {
            _os: os,
            _age_path: age_path,
        }
    }

    pub fn unlock(&self, _passphrase: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }
}

impl SecretStore for FallbackStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(store_not_implemented())
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }
}

/// The OS keychain (service `sendrook`).
pub struct KeyringStore {
    _private: (),
}

impl KeyringStore {
    pub fn new() -> Result<Self, SecretError> {
        Err(store_not_implemented())
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(store_not_implemented())
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(store_not_implemented())
    }
}

/// Store key of variable `var_key` in `scope` of workspace `workspace_id`:
/// `sendrook/<ws>/<env|collection|folder id or globals>/<key>`; machine secrets
/// (client certificate, proxy) are per host: `sendrook/app/<kind>/<host>`.
pub fn secret_key(workspace_id: &Id, scope: &SecretScope, var_key: &str) -> String {
    match scope {
        SecretScope::Globals => format!("sendrook/{workspace_id}/globals/{var_key}"),
        SecretScope::Environment { id }
        | SecretScope::Collection { id }
        | SecretScope::Folder { id } => format!("sendrook/{workspace_id}/{id}/{var_key}"),
        SecretScope::ClientCert { host } => format!("sendrook/app/client_cert/{host}"),
        SecretScope::Proxy { host } => format!("sendrook/app/proxy/{host}"),
    }
}

impl Engine {
    /// Stores `value` for the secret variable `key` of `scope`.
    pub async fn secret_set(
        &self,
        _scope: SecretScope,
        _key: String,
        _value: String,
    ) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// The stored value of the secret variable `key` of `scope`.
    pub async fn secret_reveal(
        &self,
        _scope: SecretScope,
        _key: String,
    ) -> Result<Option<String>, EngineError> {
        Err(not_implemented())
    }

    /// Opens the age file store with `passphrase`.
    pub async fn secret_unlock(&self, _passphrase: String) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// Moves the text at `start..end` (UTF-16) of `field` of request `request_id` into
    /// a new secret variable `name` of `scope`, leaving `{{name}}` in the draft.
    #[allow(clippy::too_many_arguments)]
    pub async fn secret_extract(
        &self,
        _request_id: Id,
        _field: TemplateField,
        _start: u32,
        _end: u32,
        _name: String,
        _scope: SecretScope,
        _expected_revision: u64,
    ) -> Result<RequestDraft, EngineError> {
        Err(not_implemented())
    }
}
