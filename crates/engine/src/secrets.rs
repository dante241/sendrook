//! Secret variable values: the engine calls that read and write secrets through the
//! secret stores the composition root hands in.

use std::path::Path;
use std::sync::Arc;

use sendrook_model::{AiProvider, Item, SecretScope, Variable, Workspace};
use sendrook_storage::{SecretStore, secret_key};
use tokio::runtime::Handle;

use crate::{Engine, EngineError, Session, config};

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
    /// The secret store of the workspace at `root`.
    pub(crate) fn secret_store(&self, root: &Path) -> Arc<dyn SecretStore> {
        self.shared.options.secret_store.for_root(root)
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
