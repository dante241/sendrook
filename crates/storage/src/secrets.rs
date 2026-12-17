//! Secret variable values: the [`SecretStore`] port, the per-root [`SecretStores`]
//! port, the stores that need no OS service, and the store key format.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use sendrook_model::{Id, SecretScope};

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

/// The secret store of each workspace root.
pub trait SecretStores: Send + Sync {
    fn for_root(&self, root: &Path) -> Arc<dyn SecretStore>;
}

/// The same store for every workspace root.
pub struct OneStore(pub Arc<dyn SecretStore>);

impl SecretStores for OneStore {
    fn for_root(&self, _root: &Path) -> Arc<dyn SecretStore> {
        self.0.clone()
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

/// Store key of variable `var_key` in `scope` of workspace `workspace_id`:
/// `sendrook/<ws>/<env|collection|folder id or globals>/<key>`; machine secrets
/// (client certificate, proxy) are per host: `sendrook/app/<kind>/<host>`; an
/// assistant API key is per provider: `sendrook/app/ai/<provider>`; the MCP server token
/// is one machine key: `sendrook/app/mcp_server/token`.
pub fn secret_key(workspace_id: &Id, scope: &SecretScope, var_key: &str) -> String {
    match scope {
        SecretScope::Globals => format!("sendrook/{workspace_id}/globals/{var_key}"),
        SecretScope::Environment { id }
        | SecretScope::Collection { id }
        | SecretScope::Folder { id } => format!("sendrook/{workspace_id}/{id}/{var_key}"),
        SecretScope::ClientCert { host } => format!("sendrook/app/client_cert/{host}"),
        SecretScope::Proxy { host } => format!("sendrook/app/proxy/{host}"),
        SecretScope::Ai { provider } => format!("sendrook/app/ai/{}", provider.as_str()),
        SecretScope::McpServer => "sendrook/app/mcp_server/token".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_set_get_delete_counts_gets() {
        let store = MemoryStore::default();
        store.set("k", "v").unwrap();
        assert_eq!(store.get("k").unwrap().as_deref(), Some("v"));
        assert_eq!(store.get_calls(), 1);
        store.delete("k").unwrap();
        assert_eq!(store.get("k").unwrap(), None);
        assert_eq!(store.get_calls(), 2);
    }

    #[test]
    fn unavailable_store_fails_every_call_with_store_unavailable() {
        let store = UnavailableStore;
        let code = "secret.store_unavailable";
        assert_eq!(store.get("k").unwrap_err().code(), code);
        assert_eq!(store.set("k", "v").unwrap_err().code(), code);
        assert_eq!(store.delete("k").unwrap_err().code(), code);
        assert!(store.in_workspace_only());
    }

    #[test]
    fn secret_key_formats_workspace_scope_and_var() {
        let ws: Id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let env: Id = "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap();
        assert_eq!(
            secret_key(&ws, &SecretScope::Globals, "token"),
            format!("sendrook/{ws}/globals/token")
        );
        assert_eq!(
            secret_key(&ws, &SecretScope::Environment { id: env }, "token"),
            format!("sendrook/{ws}/{env}/token")
        );
    }

    #[test]
    fn one_store_returns_the_same_store_for_every_root() {
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let stores = OneStore(store.clone());
        let a = stores.for_root(Path::new("/a"));
        let b = stores.for_root(Path::new("/b"));
        assert!(Arc::ptr_eq(&a, &store));
        assert!(Arc::ptr_eq(&b, &store));
    }
}
