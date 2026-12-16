//! Environments, globals and collection/folder configuration.
//!
//! Every write goes through [`Engine::commit`]'s refresh + atomic save, guarded by
//! the session's `vars_revision` (CAS), and publishes a [`WorkspaceEvent`] carrying
//! the active environment and the new revision to every window of the workspace.

use std::collections::BTreeSet;
use std::io;

use sendrook_model::{
    Auth, EnvDeleteReceipt, EnvSources, Environment, EnvironmentSnapshot, Extra, Id, Item,
    ItemConfig, KeyValue, Request, Scripts, SecretScope, UndoId, VarScopes, Variable, Variables,
    Workspace, WorkspaceEvent,
};
use sendrook_workspace::WorkspaceError;
use tokio::runtime::Handle;

use crate::{Engine, EngineError, Session, tree_of, undo};
use sendrook_storage::{SecretError, secret_key};

/// The session's `active_env` when that environment exists.
pub(crate) fn active_env(s: &Session) -> Option<Id> {
    s.active_env
        .filter(|id| s.workspace.environments.iter().any(|e| e.id == *id))
}

/// Whether variables, environments or container config differ between `a` and `b`.
pub(crate) fn vars_changed(a: &Workspace, b: &Workspace) -> bool {
    a.variables != b.variables || a.environments != b.environments || configs(a) != configs(b)
}

type Config<'a> = (Id, &'a [Variable], &'a [KeyValue]);

fn configs(ws: &Workspace) -> Vec<Config<'_>> {
    fn walk<'a>(items: &'a [Item], out: &mut Vec<Config<'a>>) {
        for item in items {
            if let Item::Folder(f) = item {
                out.push((f.id, f.variables.as_slice(), f.headers.as_slice()));
                walk(&f.items, out);
            }
        }
    }
    let mut out = vec![];
    for c in &ws.collections {
        out.push((c.id, c.variables.as_slice(), c.headers.as_slice()));
        walk(&c.items, &mut out);
    }
    out
}

/// Variables of collection or folder `id` in `ws`.
pub(crate) fn container_vars(ws: &Workspace, id: Id) -> Option<&[Variable]> {
    configs(ws).into_iter().find(|c| c.0 == id).map(|c| c.1)
}

/// Store keys of every secret row of `ws`.
fn secret_keys(ws: &Workspace) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut add = |scope: SecretScope, rows: &[Variable]| {
        for v in rows.iter().filter(|v| v.secret) {
            out.insert(secret_key(&ws.id, &scope, &v.key));
        }
    };
    add(SecretScope::Globals, &ws.variables);
    for e in &ws.environments {
        add(SecretScope::Environment { id: e.id }, &e.variables);
    }
    // Collection and folder keys share one layout (`<ws>/<id>/<key>`).
    for (id, rows, _) in configs(ws) {
        add(SecretScope::Folder { id }, rows);
    }
    out
}

/// Clears the value of every secret row of `ws`: values live only in the store.
fn blank_secrets(ws: &mut Workspace) {
    fn blank(rows: &mut [Variable]) {
        for v in rows.iter_mut().filter(|v| v.secret) {
            v.value.clear();
        }
    }
    fn walk(items: &mut [Item]) {
        for item in items {
            if let Item::Folder(f) = item {
                blank(&mut f.variables);
                walk(&mut f.items);
            }
        }
    }
    blank(&mut ws.variables);
    for e in &mut ws.environments {
        blank(&mut e.variables);
    }
    for c in &mut ws.collections {
        blank(&mut c.variables);
        walk(&mut c.items);
    }
}

/// The workspace event of `s` after a change of its variables or selection.
pub(crate) fn vars_event(s: &Session) -> WorkspaceEvent {
    WorkspaceEvent {
        tree: tree_of(&s.root, &s.workspace, s.read_only),
        changed: vec![],
        removed: vec![],
        conflicts: vec![],
        active_env: active_env(s),
        vars_revision: s.vars_revision,
    }
}

fn snapshot(s: &Session) -> EnvironmentSnapshot {
    let mut environments = s.workspace.environments.clone();
    environments.sort_by_cached_key(|e| (e.name.to_lowercase(), e.id));
    EnvironmentSnapshot {
        environments,
        globals: s.workspace.variables.clone(),
        active: active_env(s),
        revision: s.vars_revision,
        local: s.env_values.clone(),
    }
}

/// `name` trimmed; blank → `env.invalid_name`, taken (case-insensitively) by an
/// environment other than `own` → `env.duplicate_name`.
fn checked_name(ws: &Workspace, name: &str, own: Option<Id>) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EngineError::EnvInvalidName);
    }
    let lower = name.to_lowercase();
    if ws
        .environments
        .iter()
        .any(|e| Some(e.id) != own && e.name.trim().to_lowercase() == lower)
    {
        return Err(EngineError::EnvDuplicateName(name.to_owned()));
    }
    Ok(name.to_owned())
}

fn env_index(ws: &Workspace, id: Id) -> Result<usize, EngineError> {
    ws.environments
        .iter()
        .position(|e| e.id == id)
        .ok_or_else(|| EngineError::EnvNotFound(id.to_string()))
}

/// `"<name> copy"`, else `"<name> copy 2"`, `"<name> copy 3"`… whichever is free
/// (case-insensitively).
fn copy_name(ws: &Workspace, name: &str) -> String {
    let taken = |n: &str| {
        let lower = n.to_lowercase();
        ws.environments
            .iter()
            .any(|e| e.name.trim().to_lowercase() == lower)
    };
    let base = format!("{} copy", name.trim());
    if !taken(&base) {
        return base;
    }
    (2u32..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !taken(n))
        .unwrap_or(base)
}

/// Every request of `ws`.
fn requests(ws: &Workspace) -> Vec<&Request> {
    fn walk<'a>(items: &'a [Item], out: &mut Vec<&'a Request>) {
        for item in items {
            match item {
                Item::Request(r) => out.push(r),
                Item::Folder(f) => walk(&f.items, out),
            }
        }
    }
    let mut out = vec![];
    for c in &ws.collections {
        walk(&c.items, &mut out);
    }
    out
}

/// Names of the `{{variables}}` written in the fields of `request` (not those of
/// the values they expand to).
fn referenced_names(request: &Request) -> BTreeSet<String> {
    // With no variable defined, every variable token is reported as undefined.
    sendrook_template::analyze(request, &VarScopes::default())
        .into_iter()
        .filter(|i| i.diagnostic.code == "template.undefined")
        .filter_map(|i| i.diagnostic.args.get("name").cloned())
        .collect()
}

/// Variables, headers, auth and scripts of a collection or folder.
type ConfigMut<'a> = (
    &'a mut Vec<Variable>,
    &'a mut Vec<KeyValue>,
    &'a mut Auth,
    &'a mut Scripts,
);

/// Variables, headers, auth and scripts of collection or folder `id` in `ws`.
fn config_mut(ws: &mut Workspace, id: Id) -> Option<ConfigMut<'_>> {
    fn walk(items: &mut [Item], id: Id) -> Option<ConfigMut<'_>> {
        items.iter_mut().find_map(|item| match item {
            Item::Folder(f) => {
                if f.id == id {
                    Some((
                        &mut f.variables,
                        &mut f.headers,
                        &mut f.auth,
                        &mut f.scripts,
                    ))
                } else {
                    walk(&mut f.items, id)
                }
            }
            Item::Request(_) => None,
        })
    }
    ws.collections.iter_mut().find_map(|c| {
        if c.id == id {
            Some((
                &mut c.variables,
                &mut c.headers,
                &mut c.auth,
                &mut c.scripts,
            ))
        } else {
            walk(&mut c.items, id)
        }
    })
}

fn item_config_of(s: &mut Session, id: Id) -> Result<ItemConfig, EngineError> {
    let revision = s.vars_revision;
    let (variables, headers, auth, scripts) =
        config_mut(&mut s.workspace, id).ok_or(EngineError::NotFound(id))?;
    Ok(ItemConfig {
        id,
        variables: variables.clone(),
        headers: headers.clone(),
        auth: auth.clone(),
        revision,
        scripts: scripts.clone(),
    })
}

/// Rows of `old` whose key `new` changes in place (same row count, the old key
/// gone and the new one not there before): `(old key, new key)`.
fn renamed_keys(old: &[Variable], new: &[Variable]) -> Vec<(String, String)> {
    if old.len() != new.len() {
        return vec![];
    }
    old.iter()
        .zip(new)
        .filter(|(o, n)| {
            o.key != n.key
                && !new.iter().any(|v| v.key == o.key)
                && !old.iter().any(|v| v.key == n.key)
        })
        .map(|(o, n)| (o.key.clone(), n.key.clone()))
        .collect()
}

impl Engine {
    /// Writes `f`'s change of variables/environments when `expected` is the current
    /// `vars_revision`, then bumps it and publishes the event. Secret rows are written
    /// without value and never change the store; entries of secret rows that are
    /// gone (row or environment removed, flag cleared) are deleted first.
    pub(crate) async fn write_vars<T>(
        &self,
        s: &mut Session,
        expected: u64,
        f: impl FnOnce(&mut Workspace) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        // A change made outside since the last read bumps the revision here first.
        self.refresh(s).await?;
        if expected != s.vars_revision {
            return Err(EngineError::StaleVarsRevision);
        }
        let mut ws = s.workspace.clone();
        let out = f(&mut ws)?;
        blank_secrets(&mut ws);
        let gone: Vec<String> = secret_keys(&s.workspace)
            .difference(&secret_keys(&ws))
            .cloned()
            .collect();
        if !gone.is_empty() {
            let store = self.secret_store(&s.root);
            self.blocking(move || {
                gone.iter().try_for_each(|k| match store.delete(k) {
                    // Nothing can be stored where there is no store.
                    Err(SecretError::Unavailable) => Ok(()),
                    r => r,
                })
            })
            .await??;
        }
        self.write(s, move |w| {
            *w = ws;
            Ok(())
        })
        .await?;
        // Same order as a reload (file name), so the watcher sees no difference.
        let index = &s.index;
        s.workspace
            .environments
            .sort_by(|a, b| index.path(a.id).cmp(&index.path(b.id)));
        s.vars_revision += 1;
        Ok(out)
    }

    /// Writes `active_env` of `local.yaml` (keeping everything else in it).
    async fn write_active(&self, s: &mut Session, id: Option<Id>) -> Result<(), EngineError> {
        let root = s.root.clone();
        self.blocking(move || {
            let mut local = sendrook_workspace::read_local(&root)?;
            local.active_env = id;
            sendrook_workspace::write_local(&root, &local)
        })
        .await??;
        s.active_env = id;
        Ok(())
    }

    pub(crate) fn publish_vars(&self, s: &Session) {
        // Nobody listening is fine.
        let _ = self.events.send(vars_event(s));
    }

    pub async fn environments(&self) -> Result<EnvironmentSnapshot, EngineError> {
        Ok(snapshot(&*self.session().await?))
    }

    /// Sets the workspace's `active_env`; `None` clears it.
    pub async fn select_environment(
        &self,
        id: Option<Id>,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        if let Some(id) = id {
            env_index(&s.workspace, id)?;
        }
        self.write_active(&mut s, id).await?;
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    pub async fn create_environment(
        &self,
        name: String,
        expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        self.write_vars(&mut s, expected_revision, |ws| {
            let name = checked_name(ws, &name, None)?;
            ws.environments.push(Environment {
                id: Id::new(),
                name,
                color: None,
                variables: vec![],
                extra: Extra::new(),
            });
            Ok(())
        })
        .await?;
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    /// Copies environment `id` as `"<name> copy"` right after it: same colour and
    /// rows, but secret rows without a value (nothing is copied in the store).
    pub async fn duplicate_environment(&self, id: Id) -> Result<Environment, EngineError> {
        let mut s = self.session().await?;
        self.refresh(&mut s).await?;
        let revision = s.vars_revision;
        let copy = self
            .write_vars(&mut s, revision, |ws| {
                let i = env_index(ws, id)?;
                let source = &ws.environments[i];
                let mut copy = Environment {
                    id: Id::new(),
                    name: copy_name(ws, &source.name),
                    ..source.clone()
                };
                for v in copy.variables.iter_mut().filter(|v| v.secret) {
                    v.value.clear();
                }
                ws.environments.insert(i + 1, copy.clone());
                Ok(copy)
            })
            .await?;
        self.publish_vars(&s);
        Ok(copy)
    }

    /// How many requests of the workspace write `{{name}}` of a variable of
    /// environment `id` in one of their fields (a request counts once); with
    /// `variable`, only that variable of the environment counts.
    pub async fn environment_usage(
        &self,
        id: Id,
        variable: Option<&str>,
    ) -> Result<u32, EngineError> {
        let s = self.session().await?;
        let ws = &s.workspace;
        let names: BTreeSet<&str> = ws.environments[env_index(ws, id)?]
            .variables
            .iter()
            .map(|v| v.key.as_str())
            .filter(|key| variable.is_none_or(|name| name == *key))
            .collect();
        let used = requests(ws)
            .into_iter()
            .filter(|r| {
                referenced_names(r)
                    .iter()
                    .any(|n| names.contains(n.as_str()))
            })
            .count();
        Ok(u32::try_from(used).unwrap_or(u32::MAX))
    }

    /// Sets (`Some`) or clears (`None`) this machine's value of variable `name` of
    /// environment `env_id` in `local.yaml`. Secret variables have no local value.
    pub async fn set_local_env_value(
        &self,
        env_id: Id,
        name: String,
        value: Option<String>,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        let ws = &s.workspace;
        let row = ws.environments[env_index(ws, env_id)?]
            .variables
            .iter()
            .find(|v| v.key == name)
            .ok_or_else(|| EngineError::EnvVariableNotFound { name: name.clone() })?;
        if row.secret {
            return Err(EngineError::EnvLocalSecret { name });
        }
        let root = s.root.clone();
        let env_values = self
            .blocking(move || {
                let mut local = sendrook_workspace::read_local(&root)?;
                let values = local.env_values.entry(env_id).or_default();
                match value {
                    Some(v) => values.insert(name, v),
                    None => values.remove(&name),
                };
                if values.is_empty() {
                    local.env_values.remove(&env_id);
                }
                sendrook_workspace::write_local(&root, &local)?;
                Ok::<_, EngineError>(local.env_values)
            })
            .await??;
        s.env_values = env_values;
        // Other windows reload their environments on a new revision.
        s.vars_revision += 1;
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    /// The workspace `.env` and the process environment, as a send reads them now.
    pub async fn environment_sources(&self) -> Result<EnvSources, EngineError> {
        let root = self.session().await?.root.clone();
        self.blocking(move || {
            let os: Variables = std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect();
            EnvSources {
                dotenv: crate::vars::read_dotenv(&root).0,
                os,
            }
        })
        .await
    }

    /// The text of the file of environment `id` as it is on disk.
    pub async fn environment_yaml(&self, id: Id) -> Result<String, EngineError> {
        let path = {
            let s = self.session().await?;
            env_index(&s.workspace, id)?;
            let rel = s
                .index
                .path(id)
                .ok_or_else(|| EngineError::EnvNotFound(id.to_string()))?;
            s.root.join(rel)
        };
        self.blocking(move || {
            std::fs::read_to_string(&path).map_err(|source| {
                EngineError::from(match source.kind() {
                    io::ErrorKind::NotFound => WorkspaceError::NotFound { path },
                    _ => WorkspaceError::Io { path, source },
                })
            })
        })
        .await?
    }

    pub async fn save_environment(
        &self,
        env: Environment,
        expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        let env_id = env.id;
        let renames = s
            .workspace
            .environments
            .iter()
            .find(|e| e.id == env_id)
            .map(|old| renamed_keys(&old.variables, &env.variables))
            .unwrap_or_default();
        self.write_vars(&mut s, expected_revision, |ws| {
            let i = env_index(ws, env.id)?;
            let name = checked_name(ws, &env.name, Some(env.id))?;
            ws.environments[i] = Environment { name, ..env };
            Ok(())
        })
        .await?;
        // A renamed row keeps its local value: it moves to the new name.
        let moves = s
            .env_values
            .get(&env_id)
            .is_some_and(|values| renames.iter().any(|(old, _)| values.contains_key(old)));
        if moves {
            let root = s.root.clone();
            s.env_values = self
                .blocking(move || {
                    let mut local = sendrook_workspace::read_local(&root)?;
                    if let Some(values) = local.env_values.get_mut(&env_id) {
                        for (old, new) in renames {
                            if let Some(v) = values.remove(&old) {
                                values.insert(new, v);
                            }
                        }
                    }
                    sendrook_workspace::write_local(&root, &local)?;
                    Ok::<_, EngineError>(local.env_values)
                })
                .await??;
        }
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    /// Deletes environment `id` (clearing it as the active one); the receipt's
    /// `undo` brings it back with its secret values, active again if it was.
    pub async fn delete_environment(
        &self,
        id: Id,
        expected_revision: u64,
    ) -> Result<EnvDeleteReceipt, EngineError> {
        let mut s = self.session().await?;
        // Values of its secret rows: the delete removes them from the store.
        let keys: Vec<String> = s
            .workspace
            .environments
            .iter()
            .filter(|e| e.id == id)
            .flat_map(|e| e.variables.iter().filter(|v| v.secret))
            .map(|v| secret_key(&s.workspace.id, &SecretScope::Environment { id }, &v.key))
            .collect();
        let store = self.secret_store(&s.root);
        let secrets: Vec<(String, String)> = self
            .blocking(move || {
                keys.into_iter()
                    .filter_map(|k| match store.get(&k) {
                        Ok(v) => v.map(|v| Ok((k, v))),
                        // Nothing is stored where there is no store.
                        Err(SecretError::Unavailable) => None,
                        Err(e) => Some(Err(e)),
                    })
                    .collect::<Result<_, _>>()
            })
            .await??;
        // Cleared first, so nothing can fail once the file went to the bin.
        let active = s.active_env == Some(id);
        if active {
            self.write_active(&mut s, None).await?;
        }
        let removed = self
            .write_vars(&mut s, expected_revision, |ws| {
                let i = env_index(ws, id)?;
                Ok((i, ws.environments.remove(i)))
            })
            .await;
        let (index, env) = match removed {
            Ok(r) => r,
            Err(e) => {
                if active {
                    // Best effort: the delete's error is the one reported.
                    let _ = self.write_active(&mut s, Some(id)).await;
                }
                return Err(e);
            }
        };
        let undo = s.undo.push(
            &self.shared.undo_ids,
            undo::Entry::Environment(undo::EnvDeleted {
                env,
                index,
                active,
                secrets,
            }),
        );
        self.publish_vars(&s);
        Ok(EnvDeleteReceipt {
            snapshot: snapshot(&s),
            undo,
            warnings: std::mem::take(&mut s.untrashed),
        })
    }

    /// Puts the environment of delete `undo` back: same id, variables and secret
    /// values, and active again if it was when deleted.
    pub async fn restore_environment(
        &self,
        undo: UndoId,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        let d = s
            .undo
            .get(undo)
            .and_then(undo::Entry::environment)
            .ok_or(EngineError::UndoExpired)?;
        let (env, index, active, secrets) = (d.env.clone(), d.index, d.active, d.secrets.clone());
        let id = env.id;
        self.refresh(&mut s).await?;
        let revision = s.vars_revision;
        self.write_vars(&mut s, revision, |ws| {
            ws.environments.retain(|e| e.id != id);
            let at = index.min(ws.environments.len());
            ws.environments.insert(at, env);
            Ok(())
        })
        .await?;
        let store = self.secret_store(&s.root);
        self.blocking(move || {
            secrets.iter().try_for_each(|(k, v)| match store.set(k, v) {
                // Nothing can be stored where there is no store.
                Err(SecretError::Unavailable) => Ok(()),
                r => r,
            })
        })
        .await??;
        if active {
            self.write_active(&mut s, Some(id)).await?;
        }
        s.undo.remove(undo);
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    pub async fn set_globals(
        &self,
        variables: Vec<Variable>,
        expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        let mut s = self.session().await?;
        self.write_vars(&mut s, expected_revision, |ws| {
            ws.variables = variables;
            Ok(())
        })
        .await?;
        self.publish_vars(&s);
        Ok(snapshot(&s))
    }

    /// Variables, headers and auth of a collection or folder.
    pub async fn item_config(&self, id: Id) -> Result<ItemConfig, EngineError> {
        item_config_of(&mut *self.session().await?, id)
    }

    pub async fn set_item_config(
        &self,
        id: Id,
        variables: Vec<Variable>,
        headers: Vec<KeyValue>,
        auth: Auth,
        expected_revision: u64,
    ) -> Result<ItemConfig, EngineError> {
        let mut s = self.session().await?;
        self.write_vars(&mut s, expected_revision, |ws| {
            let (v, h, a, _) = config_mut(ws, id).ok_or(EngineError::NotFound(id))?;
            *v = variables;
            *h = headers;
            *a = auth;
            Ok(())
        })
        .await?;
        self.publish_vars(&s);
        item_config_of(&mut s, id)
    }

    /// Replaces the scripts of a collection or folder, with the same revision check as
    /// [`Engine::set_item_config`].
    pub async fn set_item_scripts(
        &self,
        id: Id,
        scripts: Scripts,
        expected_revision: u64,
    ) -> Result<ItemConfig, EngineError> {
        let mut s = self.session().await?;
        self.write_vars(&mut s, expected_revision, |ws| {
            let (_, _, _, sc) = config_mut(ws, id).ok_or(EngineError::NotFound(id))?;
            *sc = scripts;
            Ok(())
        })
        .await?;
        self.publish_vars(&s);
        item_config_of(&mut s, id)
    }

    /// The id of the environment named (case-insensitively) or identified by `name_or_id`.
    pub async fn find_environment(&self, name_or_id: &str) -> Result<Id, EngineError> {
        let s = self.session().await?;
        let envs = &s.workspace.environments;
        if let Ok(id) = name_or_id.parse::<Id>()
            && envs.iter().any(|e| e.id == id)
        {
            return Ok(id);
        }
        let lower = name_or_id.trim().to_lowercase();
        let mut hits = envs
            .iter()
            .filter(|e| e.name.trim().to_lowercase() == lower);
        match (hits.next(), hits.next()) {
            (Some(e), None) => Ok(e.id),
            (Some(_), Some(_)) => Err(EngineError::EnvAmbiguous(name_or_id.to_owned())),
            _ => Err(EngineError::EnvNotFound(name_or_id.to_owned())),
        }
    }

    /// Sync wrapper over [`Engine::find_environment`]; refuses to run inside an async runtime.
    pub fn find_environment_blocking(&self, name_or_id: &str) -> Result<Id, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.find_environment(name_or_id))
    }
}
