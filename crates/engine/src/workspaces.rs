//! Recent-workspace management by path. A root open in a window is changed through its
//! live engine (its save path, watcher and drafts); any other through a short session
//! that is dropped before the call returns. Trashing an open root is refused; moving
//! one moves its live session along.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use sendrook_model::{
    FileChangePolicy, Id, Item, RequestSettings, SettingsTarget, Workspace, WorkspaceEntry,
    WorkspaceEnv, WorkspaceInfo,
};
use sendrook_workspace::{MANIFEST, WorkspaceError};

use crate::config::vars_event;
use crate::history::HistoryState;
use crate::{
    Engine, EngineError, Session, WorkspaceRegistry, cookies, path_str, publish, root_of, secrets,
    watch,
};
use sendrook_storage::{SecretError, SecretStore};

impl WorkspaceRegistry {
    /// The recent workspaces, in `recent_workspaces` order.
    pub fn list(&self) -> Vec<WorkspaceEntry> {
        self.shared()
            .recent_workspaces()
            .iter()
            .map(|p| self.entry(Path::new(p)))
            .collect()
    }

    pub async fn info(&self, path: &Path) -> Result<WorkspaceInfo, EngineError> {
        let engine = self.engine_at(path).await?;
        self.info_of(&engine, path).await
    }

    /// Sets the name in `sendrook.yaml` to `name` trimmed (`workspace.invalid_name` if blank).
    pub async fn rename(&self, path: &Path, name: &str) -> Result<WorkspaceInfo, EngineError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(EngineError::WorkspaceInvalidName);
        }
        let engine = self.engine_at(path).await?;
        {
            let mut s = engine.session().await?;
            engine
                .commit(&mut s, |ws| {
                    ws.name = name.to_owned();
                    Ok(())
                })
                .await?;
            // Every window of the workspace shows the new name.
            engine.publish_vars(&s);
        }
        self.info_of(&engine, path).await
    }

    /// Renames the folder of a workspace to `to` (same volume); its recent entry is
    /// replaced in place. An open workspace keeps its session (drafts, undo, tabs):
    /// it is reopened at `to` and every window showing it follows.
    pub async fn move_to(&self, path: &Path, to: &Path) -> Result<WorkspaceInfo, EngineError> {
        let root = self.canonical(path).await?;
        match self.live(&root) {
            Some(engine) => {
                let moved = engine.move_root(to).await?;
                self.rekey(&root, moved);
            }
            None => {
                let (from, dest) = (root.clone(), to.to_path_buf());
                self.blocking(move || rename(&from, &dest)).await??;
            }
        }
        self.replace_recent(path, &root, to)?;
        self.info(to).await
    }

    /// Sets (`Some`) or clears this checkout's file change policy in `local.yaml`.
    pub async fn set_file_change(
        &self,
        path: &Path,
        policy: Option<FileChangePolicy>,
    ) -> Result<WorkspaceInfo, EngineError> {
        let engine = self.engine_at(path).await?;
        {
            let mut s = engine.session().await?;
            let root = s.root.clone();
            engine
                .blocking(move || {
                    let mut local = sendrook_workspace::read_local(&root)?;
                    local.file_change = policy;
                    sendrook_workspace::write_local(&root, &local)
                })
                .await??;
            s.file_change = policy;
        }
        self.info_of(&engine, path).await
    }

    /// Sets whether this checkout reloads requests changed on disk (`local.yaml`).
    pub async fn set_reload(
        &self,
        path: &Path,
        reload: bool,
    ) -> Result<WorkspaceInfo, EngineError> {
        let engine = self.engine_at(path).await?;
        {
            let mut s = engine.session().await?;
            let root = s.root.clone();
            engine
                .blocking(move || {
                    let mut local = sendrook_workspace::read_local(&root)?;
                    local.reload_on_change = reload;
                    sendrook_workspace::write_local(&root, &local)
                })
                .await??;
            s.reload_on_change = reload;
        }
        self.info_of(&engine, path).await
    }

    /// The workspace the app opens on start without one: none while the Welcome
    /// window is wanted, else the most recent one whose `sendrook.yaml` still exists.
    pub fn startup_workspace(&self) -> Option<String> {
        let settings = self.shared().user_settings();
        if settings.show_welcome {
            return None;
        }
        settings
            .recent_workspaces
            .into_iter()
            .find(|p| Path::new(p).join(MANIFEST).is_file())
    }

    /// Sets (`Some`, an environment of the workspace) or removes `default_env`.
    pub async fn set_default_env(
        &self,
        path: &Path,
        env: Option<Id>,
    ) -> Result<WorkspaceInfo, EngineError> {
        let engine = self.engine_at(path).await?;
        {
            let mut s = engine.session().await?;
            engine
                .commit(&mut s, |ws| {
                    if let Some(id) = env
                        && !ws.environments.iter().any(|e| e.id == id)
                    {
                        return Err(EngineError::NotFound(id));
                    }
                    ws.default_env = env;
                    Ok(())
                })
                .await?;
        }
        self.info_of(&engine, path).await
    }

    /// Sets the workspace-level request settings.
    pub async fn set_defaults(
        &self,
        path: &Path,
        settings: RequestSettings,
    ) -> Result<WorkspaceInfo, EngineError> {
        let engine = self.engine_at(path).await?;
        engine
            .set_settings(SettingsTarget::Workspace, settings)
            .await?;
        self.info_of(&engine, path).await
    }

    /// Drops `path` from the recent workspaces; no file changes.
    pub fn forget(&self, path: &Path) -> Result<(), EngineError> {
        let root = root_of(path);
        let gone = self.recent_matching(path, &root);
        self.shared()
            .edit_recent(|s| s.recent_workspaces.retain(|p| !gone.contains(p)))?;
        Ok(())
    }

    /// Replaces the recent entry `path` in place with `to`, which must hold a workspace.
    pub async fn relocate(&self, path: &Path, to: &Path) -> Result<WorkspaceEntry, EngineError> {
        let dest = to.to_path_buf();
        let found = self.blocking(move || dest.join(MANIFEST).is_file()).await?;
        if !found {
            return Err(WorkspaceError::NotFound {
                path: to.to_path_buf(),
            }
            .into());
        }
        let root = self.canonical(path).await?;
        self.replace_recent(path, &root, to)?;
        Ok(self.entry(to))
    }

    /// Deletes the secrets and cookie jar of a workspace no window has open, puts its
    /// root folder into the bin and drops it from the recent workspaces. Secrets and
    /// jar are kept when another workspace (open or recent) has the same id, since
    /// they are keyed by it; a locked or missing secret store holds nothing to delete
    /// here. Without a bin, or when deleting or the bin fails, nothing changes
    /// (`workspace.trash_unavailable` for the bin): what was deleted is put back.
    pub async fn trash(&self, path: &Path) -> Result<(), EngineError> {
        let root = self.canonical(path).await?;
        let in_use = || EngineError::WorkspaceInUse {
            path: path.to_path_buf(),
        };
        if self.live(&root).is_some() {
            return Err(in_use());
        }
        let unavailable = EngineError::WorkspaceTrashUnavailable {
            path: path.to_path_buf(),
        };
        let Some(bin) = self
            .shared()
            .trash
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return Err(unavailable);
        };
        let (id, keys, store) = {
            let engine = self.engine_at(path).await?;
            let s = engine.session().await?;
            (
                s.workspace.id,
                secrets::workspace_secret_keys(&s.workspace),
                engine.secret_store(&s.root),
            )
        };
        // Held until the folder is in the bin: an open of this root waits, then finds
        // it gone.
        let slot = self.slot(&root);
        let slot = slot.lock().await;
        if slot.upgrade().is_some() {
            return Err(in_use());
        }
        let others: Vec<PathBuf> = self
            .shared()
            .recent_workspaces()
            .into_iter()
            .map(PathBuf::from)
            .chain(self.live_roots())
            .collect();
        let data_dir = self.shared().data_dir.clone();
        let history = self.shared().history_state();
        let target = root.clone();
        self.blocking(move || {
            let id_shared = others
                .iter()
                .any(|p| root_of(p) != target && manifest_id(p) == Some(id));
            let deleted = if id_shared {
                Deleted::default()
            } else {
                Deleted::take(&*store, &keys, data_dir.as_deref(), id)?
            };
            if bin.trash(&[target]).is_err() {
                deleted.put_back(&*store);
                return Err(unavailable);
            }
            // The folder is in the bin already: a failed clear only leaves entries no
            // workspace shows.
            if !id_shared
                && let Some(history) = history
                && history.store.clear(Some(id)).is_ok_and(|n| n > 0)
            {
                history.changed(Some(id));
            }
            Ok(())
        })
        .await??;
        drop(slot);
        let gone = self.recent_matching(path, &root);
        self.shared()
            .edit_recent(|s| s.recent_workspaces.retain(|p| !gone.contains(p)))?;
        Ok(())
    }

    /// Deletes the history entries of the workspace at `path`; how many there were.
    pub async fn history_clear(&self, path: &Path) -> Result<u64, EngineError> {
        let Some(history) = self.history()? else {
            return Ok(0);
        };
        let id = self.engine_at(path).await?.session().await?.workspace.id;
        let state = Arc::clone(&history);
        let cleared = self.blocking(move || state.store.clear(Some(id))).await??;
        if cleared > 0 {
            history.changed(Some(id));
        }
        Ok(cleared)
    }

    /// The open history store; `None` without a data folder, the reason when it is off.
    fn history(&self) -> Result<Option<Arc<HistoryState>>, EngineError> {
        match self.shared().history_state() {
            Some(state) => Ok(Some(state)),
            None => self.shared().history_error().map_or(Ok(None), Err),
        }
    }

    /// The live engine of `path`'s root, else a session of its own (no watcher).
    async fn engine_at(&self, path: &Path) -> Result<Arc<Engine>, EngineError> {
        let root = self.canonical(path).await?;
        if let Some(engine) = self.live(&root) {
            return Ok(engine);
        }
        let engine = Engine::with_shared(self.shared().clone());
        let dir = root.clone();
        let opened = engine
            .blocking(move || sendrook_workspace::open(&dir))
            .await??;
        let s = Session::new(root, opened, None);
        engine.set_session(&mut *engine.session.lock().await, s);
        Ok(Arc::new(engine))
    }

    async fn info_of(&self, engine: &Engine, path: &Path) -> Result<WorkspaceInfo, EngineError> {
        let (id, mut info) = {
            let s = engine.session().await?;
            let ws = &s.workspace;
            let info = WorkspaceInfo {
                path: path_str(path),
                name: ws.name.clone(),
                format_version: ws.format_version,
                request_count: request_count(ws),
                environments: ws
                    .environments
                    .iter()
                    .map(|e| WorkspaceEnv {
                        id: e.id,
                        name: e.name.clone(),
                        color: e.color,
                    })
                    .collect(),
                default_env: ws.default_env,
                settings: ws.settings.clone(),
                file_change: s.file_change,
                reload_on_change: s.reload_on_change,
                open: self.live(&s.root).is_some(),
                history: None,
            };
            (ws.id, info)
        };
        if let Ok(Some(history)) = self.history() {
            info.history = self.blocking(move || history.store.stats(id).ok()).await?;
        }
        Ok(info)
    }

    /// The entry of `path`: the name from `sendrook.yaml`, else the folder name.
    fn entry(&self, path: &Path) -> WorkspaceEntry {
        let folder = || {
            path.file_name()
                .map_or_else(|| path_str(path), |n| n.to_string_lossy().into_owned())
        };
        let manifest = path.join(MANIFEST);
        let missing = !manifest.is_file();
        let name = fs::read_to_string(&manifest)
            .ok()
            .and_then(|text| sendrook_model::from_yaml::<serde_json::Value>(&text).ok())
            .and_then(|v| Some(v.get("name")?.as_str()?.to_owned()))
            .unwrap_or_else(folder);
        WorkspaceEntry {
            path: path_str(path),
            name,
            missing,
            open: self.is_live(path),
        }
    }

    /// The stored recent entries naming `path` (as given or by canonical `root`).
    fn recent_matching(&self, path: &Path, root: &Path) -> Vec<String> {
        self.shared()
            .recent_workspaces()
            .into_iter()
            .filter(|p| Path::new(p) == path || root_of(Path::new(p)) == root)
            .collect()
    }

    /// Puts `to` where the entry of `path` is (dropping other copies of either); at the
    /// front when `path` is not listed.
    fn replace_recent(&self, path: &Path, root: &Path, to: &Path) -> Result<(), EngineError> {
        let old = self.recent_matching(path, root);
        let new = path_str(to);
        self.shared().edit_recent(|s| {
            let list = &mut s.recent_workspaces;
            let at = list.iter().position(|p| old.contains(p)).unwrap_or(0);
            list.retain(|p| !old.contains(p) && *p != new);
            list.insert(at.min(list.len()), new.clone());
        })?;
        Ok(())
    }

    pub(crate) async fn blocking<T, F>(&self, f: F) -> Result<T, EngineError>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        self.shared()
            .runtime
            .handle
            .spawn_blocking(f)
            .await
            .map_err(|e| EngineError::Internal(e.to_string()))
    }
}

impl Engine {
    /// Moves the root folder of the open session to `to` and reopens the session there,
    /// keeping its drafts, undo history and caches; the windows of this engine get the
    /// new tree in a workspace event. When the rename or the reopen fails, the folder
    /// and the session stay where they were. Returns the new canonical root.
    async fn move_root(&self, to: &Path) -> Result<PathBuf, EngineError> {
        let mut slot = self.session.lock().await;
        let s = slot.as_mut().ok_or(EngineError::NoWorkspace)?;
        let (from, dest) = (s.root.clone(), to.to_path_buf());
        // The old folder must not be reloaded while it moves.
        s._watcher = None;
        let src = from.clone();
        let moved = self
            .blocking(move || {
                rename(&src, &dest)?;
                match sendrook_workspace::open(&dest) {
                    Ok(opened) => {
                        let root = root_of(&dest);
                        let watching = watch::watch(&root);
                        Ok((root, opened, watching))
                    }
                    Err(e) => {
                        let _ = fs::rename(&dest, &src);
                        Err(EngineError::from(e))
                    }
                }
            })
            .await;
        let (root, opened, watching) = match moved {
            Ok(Ok(moved)) => moved,
            Ok(Err(e)) | Err(e) => {
                let old = from.clone();
                if let Ok(Some(w)) = self.blocking(move || watch::watch(&old)).await {
                    s._watcher = Some(watch::start(self, &from, w));
                }
                return Err(e);
            }
        };
        s._watcher = watching.map(|w| watch::start(self, &root, w));
        s.root = root.clone();
        s.workspace = opened.workspace;
        s.index = opened.file_index;
        s.read_only = opened.read_only;
        publish(&self.paths, s);
        // Nobody listening is fine: the session moved either way.
        let _ = self.events.send(vars_event(s));
        Ok(root)
    }
}

/// The `id` in `dir`'s `sendrook.yaml`, if it reads. Blocking.
fn manifest_id(dir: &Path) -> Option<Id> {
    let text = fs::read_to_string(dir.join(MANIFEST)).ok()?;
    let manifest = sendrook_model::from_yaml::<serde_json::Value>(&text).ok()?;
    serde_json::from_value(manifest.get("id")?.clone()).ok()
}

/// What trashing a workspace deleted, to put back when the bin fails.
#[derive(Default)]
struct Deleted {
    secrets: Vec<(String, String)>,
    jar: Option<(PathBuf, Vec<u8>)>,
}

impl Deleted {
    /// Deletes the secrets under `keys` and the cookie jar of workspace `id`. A
    /// locked or missing store that keeps secrets only in the workspace's age file
    /// holds none of them here (that file goes to the bin with the folder); any other
    /// store that cannot be read is an error. On error, what was deleted is put back
    /// first. Blocking.
    fn take(
        store: &dyn SecretStore,
        keys: &[String],
        data_dir: Option<&Path>,
        id: Id,
    ) -> Result<Deleted, EngineError> {
        let mut out = Deleted::default();
        for key in keys {
            let value = match store.get(key) {
                Ok(Some(value)) => value,
                Ok(None) => continue,
                Err(SecretError::Locked | SecretError::Unavailable)
                    if store.in_workspace_only() =>
                {
                    break;
                }
                Err(e) => {
                    out.put_back(store);
                    return Err(e.into());
                }
            };
            if let Err(e) = store.delete(key) {
                out.put_back(store);
                return Err(e.into());
            }
            out.secrets.push((key.clone(), value));
        }
        match cookies::take_saved(data_dir, id) {
            Ok(jar) => out.jar = jar,
            Err(source) => {
                out.put_back(store);
                return Err(WorkspaceError::Io {
                    path: data_dir.map(Path::to_path_buf).unwrap_or_default(),
                    source,
                }
                .into());
            }
        }
        Ok(out)
    }

    /// Writes back what [`Deleted::take`] deleted (best effort: the error being
    /// reported is the one that made it undo). Blocking.
    fn put_back(&self, store: &dyn SecretStore) {
        for (key, value) in &self.secrets {
            let _ = store.set(key, value);
        }
        if let Some((path, bytes)) = &self.jar {
            let _ = fs::write(path, bytes);
        }
    }
}

/// Renames folder `from` to `dest`, which must not exist yet. Blocking.
fn rename(from: &Path, dest: &Path) -> Result<(), EngineError> {
    if fs::symlink_metadata(dest).is_ok() {
        return Err(EngineError::WorkspaceMoveTargetExists {
            path: dest.to_path_buf(),
        });
    }
    fs::rename(from, dest).map_err(|source| WorkspaceError::Io {
        path: dest.to_path_buf(),
        source,
    })?;
    Ok(())
}

fn request_count(ws: &Workspace) -> u32 {
    fn count(items: &[Item]) -> u32 {
        items
            .iter()
            .map(|item| match item {
                Item::Request(_) => 1,
                Item::Folder(f) => count(&f.items),
            })
            .sum()
    }
    ws.collections.iter().map(|c| count(&c.items)).sum()
}
