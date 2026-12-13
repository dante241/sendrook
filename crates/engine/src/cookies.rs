//! The cookie jar of the open workspace: what sends use, persistence, and the
//! calls that list and edit it.
//!
//! One jar per [`Engine`], keyed to the session's workspace id and loaded lazily
//! from `<data folder in effect>/cookies/<workspace_id>.json` (persistent cookies only, 0600).
//! The revision starts at 0 when the jar is opened and grows by one per change.
//! File IO runs on the blocking pool (or the caller's thread for the sync CLI calls),
//! never on an async worker.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sendrook_http::CookieJar;
use sendrook_model::{CookieRow, CookieSnapshot, Id};
use sendrook_workspace::WorkspaceError;

use crate::{Engine, EngineError, EngineEvent};

/// The jar of the engine's workspace (`None` before any session).
#[derive(Default)]
pub(crate) struct CookieState {
    open: Arc<Mutex<Option<Open>>>,
    /// Workspace and revision last written, so a late save never overwrites a newer one.
    saved: Arc<Mutex<Option<(Id, u64)>>>,
}

impl CookieState {
    /// Follows the session to workspace `workspace_id`; reopening the same
    /// workspace keeps the jar.
    pub(crate) fn open(&self, workspace_id: Id) {
        let mut slot = lock(&self.open);
        if slot.as_ref().is_none_or(|o| o.workspace_id != workspace_id) {
            *slot = Some(Open {
                workspace_id,
                jar: None,
                revision: 0,
                version: 0,
            });
            *lock(&self.saved) = None;
        }
    }

    /// Id of the session's workspace (`None` before any session).
    pub(crate) fn workspace_id(&self) -> Option<Id> {
        lock(&self.open).as_ref().map(|o| o.workspace_id)
    }
}

struct Open {
    workspace_id: Id,
    /// `None` until first needed.
    jar: Option<Arc<CookieJar>>,
    revision: u64,
    /// `CookieJar::version` when the last change was recorded.
    version: u64,
}

/// A recorded change: the new revision and the persistent cookies to save.
struct Change {
    workspace_id: Id,
    revision: u64,
    json: String,
}

impl Open {
    /// The jar, loaded from `data_dir` on first use. Does file IO: blocking pool only.
    fn jar(&mut self, data_dir: Option<&Path>) -> Arc<CookieJar> {
        if let Some(jar) = &self.jar {
            return Arc::clone(jar);
        }
        let jar = Arc::new(load(data_dir, self.workspace_id));
        self.version = jar.version();
        self.jar = Some(Arc::clone(&jar));
        jar
    }

    /// Records a change of the jar since the last one: bumps the revision and
    /// snapshots the persistent cookies; `None` when nothing changed.
    fn record(&mut self) -> Option<Change> {
        let jar = self.jar.as_ref()?;
        let version = jar.version();
        if version == self.version {
            return None;
        }
        self.version = version;
        self.revision += 1;
        Some(Change {
            workspace_id: self.workspace_id,
            revision: self.revision,
            json: jar.to_json(),
        })
    }

    fn snapshot(&mut self, data_dir: Option<&Path>) -> CookieSnapshot {
        CookieSnapshot {
            revision: self.revision,
            cookies: self.jar(data_dir).list(),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file(data_dir: &Path, workspace_id: Id) -> PathBuf {
    data_dir
        .join("cookies")
        .join(format!("{workspace_id}.json"))
}

/// Deletes the saved jar of `workspace_id`, returning its path and bytes so it can be
/// put back; none saved is `None`. Blocking.
pub(crate) fn take_saved(
    data_dir: Option<&Path>,
    workspace_id: Id,
) -> io::Result<Option<(PathBuf, Vec<u8>)>> {
    let Some(dir) = data_dir else { return Ok(None) };
    let path = file(dir, workspace_id);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    fs::remove_file(&path)?;
    Ok(Some((path, bytes)))
}

/// The saved jar of `workspace_id`; an absent or unreadable file gives an empty jar.
fn load(data_dir: Option<&Path>, workspace_id: Id) -> CookieJar {
    data_dir
        .and_then(|d| fs::read_to_string(file(d, workspace_id)).ok())
        .and_then(|text| CookieJar::from_json(&text).ok())
        .unwrap_or_default()
}

/// Writes `change` unless a newer revision of the same workspace is already saved.
/// Does file IO: blocking pool or a sync caller only.
fn persist(saved: &Mutex<Option<(Id, u64)>>, data_dir: Option<&Path>, change: &Change) {
    let Some(dir) = data_dir else { return };
    let mut last = lock(saved);
    if last.is_some_and(|(id, rev)| id == change.workspace_id && rev >= change.revision) {
        return;
    }
    // A failed save keeps the jar in memory; the next change retries.
    if save(dir, change.workspace_id, &change.json).is_ok() {
        *last = Some((change.workspace_id, change.revision));
    }
}

/// Replaces the jar file through a 0600 temp file in the same directory.
fn save(data_dir: &Path, workspace_id: Id, json: &str) -> io::Result<()> {
    let path = file(data_dir, workspace_id);
    let dir = data_dir.join("cookies");
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(".{workspace_id}.json.tmp"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(json.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, &path)
}

/// The jar sends of `engine` use; `None` = no cookies sent or stored.
pub(crate) async fn jar(engine: &Engine) -> Option<Arc<CookieJar>> {
    let workspace_id = {
        let mut slot = lock(&engine.cookies.open);
        let open = slot.as_mut()?;
        if let Some(jar) = &open.jar {
            return Some(Arc::clone(jar));
        }
        open.workspace_id
    };
    let data_dir = engine.shared.data_dir.clone();
    let loaded = engine
        .blocking(move || load(data_dir.as_deref(), workspace_id))
        .await
        .unwrap_or_default();
    let mut slot = lock(&engine.cookies.open);
    let open = slot.as_mut()?;
    if let Some(jar) = &open.jar {
        return Some(Arc::clone(jar));
    }
    if open.workspace_id != workspace_id {
        return None;
    }
    let jar = Arc::new(loaded);
    open.version = jar.version();
    open.jar = Some(Arc::clone(&jar));
    Some(jar)
}

/// An empty jar held in memory only: never loaded, saved nor announced.
pub(crate) fn fresh_jar() -> Arc<CookieJar> {
    Arc::new(CookieJar::default())
}

/// Runs right after the transport returns (success or failure): persists `jar`
/// and announces a change.
pub(crate) async fn after_send(engine: &Engine, jar: Option<&Arc<CookieJar>>) {
    let Some(jar) = jar else { return };
    let change = {
        let mut slot = lock(&engine.cookies.open);
        let Some(open) = slot.as_mut() else { return };
        if !open.jar.as_ref().is_some_and(|j| Arc::ptr_eq(j, jar)) {
            return;
        }
        open.record()
    };
    let Some(change) = change else { return };
    let revision = change.revision;
    let (saved, data_dir) = (
        Arc::clone(&engine.cookies.saved),
        engine.shared.data_dir.clone(),
    );
    let _ = engine
        .blocking(move || persist(&saved, data_dir.as_deref(), &change))
        .await;
    engine.announce(revision);
}

impl Engine {
    fn announce(&self, revision: u64) {
        let _ = (self.engine_events).send(EngineEvent::CookiesChanged { revision });
    }

    /// Applies `edit` to the jar when `expected_revision` is current (`None`: whatever
    /// the revision).
    async fn edit_cookies(
        &self,
        expected_revision: Option<u64>,
        edit: impl FnOnce(&CookieJar) -> Result<(), EngineError> + Send + 'static,
    ) -> Result<CookieSnapshot, EngineError> {
        let (open, saved) = (
            Arc::clone(&self.cookies.open),
            Arc::clone(&self.cookies.saved),
        );
        let data_dir = self.shared.data_dir.clone();
        let (snapshot, revision) = self
            .blocking(move || {
                let data_dir = data_dir.as_deref();
                let (snapshot, change) = {
                    let mut slot = lock(&open);
                    let open = slot.as_mut().ok_or(EngineError::NoWorkspace)?;
                    let jar = open.jar(data_dir);
                    if expected_revision.is_some_and(|r| r != open.revision) {
                        return Err(EngineError::CookiesStaleRevision);
                    }
                    edit(&jar)?;
                    let change = open.record();
                    (open.snapshot(data_dir), change)
                };
                let revision = change.map(|c| {
                    persist(&saved, data_dir, &c);
                    c.revision
                });
                Ok((snapshot, revision))
            })
            .await??;
        if let Some(revision) = revision {
            self.announce(revision);
        }
        Ok(snapshot)
    }

    /// Every cookie of the jar.
    pub async fn cookies_list(&self) -> Result<CookieSnapshot, EngineError> {
        let open = Arc::clone(&self.cookies.open);
        let data_dir = self.shared.data_dir.clone();
        self.blocking(move || {
            let mut slot = lock(&open);
            let open = slot.as_mut().ok_or(EngineError::NoWorkspace)?;
            Ok(open.snapshot(data_dir.as_deref()))
        })
        .await?
    }

    /// Adds or replaces cookie `row` when `expected_revision` is current.
    pub async fn cookie_set(
        &self,
        row: CookieRow,
        expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        self.edit_cookies(Some(expected_revision), move |jar| Ok(jar.insert(row)?))
            .await
    }

    /// Removes one cookie when `expected_revision` is current.
    pub async fn cookie_delete(
        &self,
        domain: String,
        path: String,
        name: String,
        expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        self.edit_cookies(Some(expected_revision), move |jar| {
            jar.remove(&domain, &path, &name);
            Ok(())
        })
        .await
    }

    /// Removes the cookies of `domain` (all when `None`) when `expected_revision` is current.
    pub async fn cookies_clear(
        &self,
        domain: Option<String>,
        expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        self.edit_cookies(Some(expected_revision), move |jar| {
            jar.clear(domain.as_deref());
            Ok(())
        })
        .await
    }

    /// Adds the cookies of the JSON array of [`CookieRow`] in file `path`; one with the
    /// domain, path and name of a cookie in the jar replaces it. Returns how many the
    /// file holds. A file that is not such an array, or holds a row the jar refuses,
    /// adds nothing (`cookies.invalid_file`).
    pub async fn cookies_import(&self, path: &Path) -> Result<u32, EngineError> {
        let file = path.to_path_buf();
        let rows = self
            .blocking(move || {
                let bytes = fs::read(&file).map_err(|source| WorkspaceError::Io {
                    path: file.clone(),
                    source,
                })?;
                let rows: Vec<CookieRow> = serde_json::from_slice(&bytes).map_err(invalid)?;
                let scratch = CookieJar::default();
                for row in &rows {
                    scratch.insert(row.clone()).map_err(invalid)?;
                }
                Ok::<_, EngineError>(rows)
            })
            .await??;
        let count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        self.edit_cookies(None, move |jar| {
            for row in rows {
                jar.insert(row)?;
            }
            Ok(())
        })
        .await?;
        Ok(count)
    }

    /// Writes every cookie of the jar to file `path` as a JSON array of [`CookieRow`].
    pub async fn cookies_export(&self, path: &Path) -> Result<(), EngineError> {
        let rows = self.cookies_list().await?.cookies;
        let json =
            serde_json::to_vec_pretty(&rows).map_err(|e| EngineError::Internal(e.to_string()))?;
        let file = path.to_path_buf();
        self.blocking(move || sendrook_workspace::write_atomic(&file, &json))
            .await??;
        Ok(())
    }

    /// Replaces the jar with the cookie_store JSON `json` (CLI cookie jar file).
    /// Sync: saves on the caller's thread.
    pub fn cookies_import_json(&self, json: String) -> Result<(), EngineError> {
        let jar = CookieJar::from_json(&json).map_err(invalid)?;
        let change = {
            let mut slot = lock(&self.cookies.open);
            let open = slot.as_mut().ok_or(EngineError::NoWorkspace)?;
            open.version = jar.version();
            open.revision += 1;
            let change = Change {
                workspace_id: open.workspace_id,
                revision: open.revision,
                json: jar.to_json(),
            };
            open.jar = Some(Arc::new(jar));
            change
        };
        let data_dir = self.shared.data_dir.as_deref();
        persist(&self.cookies.saved, data_dir, &change);
        self.announce(change.revision);
        Ok(())
    }

    /// The unexpired persistent cookies as cookie_store JSON (CLI cookie jar file).
    /// Sync: a first use loads the jar on the caller's thread.
    pub fn cookies_export_json(&self) -> Result<String, EngineError> {
        let data_dir = self.shared.data_dir.as_deref();
        let mut slot = lock(&self.cookies.open);
        let open = slot.as_mut().ok_or(EngineError::NoWorkspace)?;
        Ok(open.jar(data_dir).to_json())
    }
}

/// `cookies.invalid_file` saying why.
fn invalid(e: impl std::fmt::Display) -> EngineError {
    EngineError::CookiesInvalidFile {
        reason: e.to_string(),
    }
}
