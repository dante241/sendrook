//! Saved load tests and monitors kept in user settings, scoped like workspace trust to
//! the engine's workspace id and root: a copy of the workspace at another root neither
//! sees nor changes them. An entry whose root is gone from disk belongs to any root of
//! its workspace id, and saving it moves it to the saving root.

use std::path::Path;
use std::sync::PoisonError;

use sendrook_model::{Id, Monitor, SavedLoadTest, SavedMock, UserSettings};

use crate::{Engine, EngineError, load, path_str, schedule};

/// Workspace id and root an entry belongs to.
pub(crate) type Scope = (Id, String);

impl Engine {
    /// Saved load tests of this workspace.
    pub fn load_tests(&self) -> Vec<SavedLoadTest> {
        let Some(scope) = self.saved_scope() else {
            return Vec::new();
        };
        let tests = self.user_settings().load_tests;
        tests.into_iter().filter(|t| in_scope(t, &scope)).collect()
    }

    /// Adds `t` to this workspace, or replaces its saved test with that id; the spec
    /// must parse and be usable.
    pub async fn save_load_test(&self, t: SavedLoadTest) -> Result<SavedLoadTest, EngineError> {
        require_name(&t.name)?;
        load::validate(&load::spec_config(&t.spec)?)?;
        let (workspace_id, root) = self.workspace_of().await?;
        let t = SavedLoadTest {
            workspace_id,
            root,
            ..t
        };
        let mut stored = t.clone();
        self.edit_settings(|s| {
            stored = upsert(&mut s.load_tests, t.clone());
            Ok(())
        })?;
        Ok(stored)
    }

    pub async fn delete_load_test(&self, id: Id) -> Result<(), EngineError> {
        let scope = self.workspace_of().await?;
        self.edit_settings(|s| remove(&mut s.load_tests, id, &scope))
    }

    /// Monitors of this workspace.
    pub fn monitors(&self) -> Vec<Monitor> {
        let Some(scope) = self.saved_scope() else {
            return Vec::new();
        };
        let monitors = self.user_settings().monitors;
        monitors
            .into_iter()
            .filter(|m| in_scope(m, &scope))
            .collect()
    }

    /// Monitors of every workspace, for the scheduler.
    pub fn all_monitors(&self) -> Vec<Monitor> {
        self.user_settings().monitors
    }

    /// Adds `m` to this workspace, or replaces its monitor with that id; the schedule
    /// must be valid.
    pub async fn save_monitor(&self, m: Monitor) -> Result<Monitor, EngineError> {
        require_name(&m.name)?;
        schedule::validate(&m.schedule)?;
        let (workspace_id, root) = self.workspace_of().await?;
        let m = Monitor {
            workspace_id,
            root,
            ..m
        };
        let mut stored = m.clone();
        self.edit_settings(|s| {
            stored = upsert(&mut s.monitors, m.clone());
            Ok(())
        })?;
        Ok(stored)
    }

    pub async fn delete_monitor(&self, id: Id) -> Result<(), EngineError> {
        let scope = self.workspace_of().await?;
        self.edit_settings(|s| remove(&mut s.monitors, id, &scope))
    }

    /// Holds back failure alerts of this workspace's monitor `id` until `until_unix_ms`.
    pub async fn mute_monitor(&self, id: Id, until_unix_ms: u64) -> Result<(), EngineError> {
        let scope = self.workspace_of().await?;
        self.mute_in(id, &scope, until_unix_ms)
    }

    /// Holds back failure alerts of the saved monitor `m`, in whichever workspace it
    /// belongs to, until `until_unix_ms`.
    pub fn mute_saved_monitor(&self, m: &Monitor, until_unix_ms: u64) -> Result<(), EngineError> {
        self.mute_in(m.id, &(m.workspace_id, m.root.clone()), until_unix_ms)
    }

    fn mute_in(&self, id: Id, scope: &Scope, until_unix_ms: u64) -> Result<(), EngineError> {
        self.edit_settings(|s| {
            let m = s.monitors.iter_mut().find(|m| is(&**m, id, scope));
            m.ok_or_else(|| not_found(id))?.mute_until_ms = Some(until_unix_ms);
            Ok(())
        })
    }

    /// Id and root of the open workspace.
    pub(crate) async fn workspace_of(&self) -> Result<Scope, EngineError> {
        let s = self.session().await?;
        Ok((s.workspace.id, path_str(&s.root)))
    }

    /// Id and root of the open workspace without waiting on the session; `None` before
    /// any session.
    pub(crate) fn saved_scope(&self) -> Option<Scope> {
        let paths = self.paths.read().unwrap_or_else(PoisonError::into_inner);
        let root = path_str(&paths.as_ref()?.0);
        Some((self.cookies.workspace_id()?, root))
    }

    /// Applies `edit` to the latest settings and writes them; on `Err` nothing is written.
    /// A change made by someone else in between is picked up and `edit` runs again.
    pub(crate) fn edit_settings(
        &self,
        mut edit: impl FnMut(&mut UserSettings) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        loop {
            let snapshot = self.user_settings_snapshot();
            let mut settings = snapshot.settings;
            edit(&mut settings)?;
            match self.set_user_settings_checked(settings, snapshot.revision) {
                Err(EngineError::StaleRevision) => continue,
                other => return other.map(drop),
            }
        }
    }
}

fn require_name(name: &str) -> Result<(), EngineError> {
    if name.trim().is_empty() {
        return Err(EngineError::SavedNameRequired);
    }
    Ok(())
}

fn not_found(id: Id) -> EngineError {
    EngineError::SavedNotFound { id: id.to_string() }
}

/// An entry kept per workspace id and root.
trait Scoped: Clone {
    fn id_mut(&mut self) -> &mut Id;
    /// Id, workspace id and root.
    fn key(&self) -> (Id, Id, &str);
}

impl Scoped for SavedLoadTest {
    fn id_mut(&mut self) -> &mut Id {
        &mut self.id
    }
    fn key(&self) -> (Id, Id, &str) {
        (self.id, self.workspace_id, &self.root)
    }
}

impl Scoped for SavedMock {
    fn id_mut(&mut self) -> &mut Id {
        &mut self.id
    }
    fn key(&self) -> (Id, Id, &str) {
        (self.id, self.workspace_id, &self.root)
    }
}

/// Whether saved mock `m` belongs to `scope`.
pub(crate) fn mock_in_scope(m: &SavedMock, scope: &Scope) -> bool {
    in_scope(m, scope)
}

/// Whether saved mock `m` is entry `id` of `scope`.
pub(crate) fn mock_is(m: &SavedMock, id: Id, scope: &Scope) -> bool {
    is(m, id, scope)
}

impl Scoped for Monitor {
    fn id_mut(&mut self) -> &mut Id {
        &mut self.id
    }
    fn key(&self) -> (Id, Id, &str) {
        (self.id, self.workspace_id, &self.root)
    }
}

/// Whether `t` has `scope`'s workspace id and either its root or a root that is gone.
fn in_scope(t: &impl Scoped, (ws, root): &Scope) -> bool {
    let (_, t_ws, t_root) = t.key();
    t_ws == *ws && (t_root == root || !Path::new(t_root).exists())
}

fn is(t: &impl Scoped, id: Id, scope: &Scope) -> bool {
    t.key().0 == id && in_scope(t, scope)
}

/// Replaces the entry of `item`'s scope with its id in place, else appends it. An id an
/// entry of another scope holds is given up for a new one, so an id names one entry and
/// a save never rewrites another workspace's entry. Returns the entry as stored.
fn upsert<T: Scoped>(list: &mut Vec<T>, mut item: T) -> T {
    let (id, ws, root) = item.key();
    let scope = (ws, root.to_owned());
    if let Some(slot) = list.iter_mut().find(|t| is(*t, id, &scope)) {
        *slot = item.clone();
        return item;
    }
    if list.iter().any(|t| t.key().0 == id) {
        *item.id_mut() = Id::new();
    }
    list.push(item.clone());
    item
}

/// Removes entry `id` of `scope`; `saved.not_found` when there is none.
fn remove<T: Scoped>(list: &mut Vec<T>, id: Id, scope: &Scope) -> Result<(), EngineError> {
    let at = list.iter().position(|t| is(t, id, scope));
    list.remove(at.ok_or_else(|| not_found(id))?);
    Ok(())
}
