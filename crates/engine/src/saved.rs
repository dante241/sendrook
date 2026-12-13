//! Saved load tests and monitors kept in user settings, scoped to the engine's workspace.

use sendrook_model::{Id, Monitor, SavedLoadTest, UserSettings};

use crate::{Engine, EngineError, load, path_str, schedule};

impl Engine {
    /// Saved load tests of this workspace.
    pub fn load_tests(&self) -> Vec<SavedLoadTest> {
        let ws = self.cookies.workspace_id();
        let tests = self.user_settings().load_tests;
        tests
            .into_iter()
            .filter(|t| Some(t.workspace_id) == ws)
            .collect()
    }

    /// Adds `t` to this workspace, or replaces the saved test with its id; the spec must
    /// parse and be usable.
    pub async fn save_load_test(&self, t: SavedLoadTest) -> Result<SavedLoadTest, EngineError> {
        require_name(&t.name)?;
        load::validate(&load::spec_config(&t.spec)?)?;
        let (workspace_id, root) = self.workspace_of().await?;
        let t = SavedLoadTest {
            workspace_id,
            root,
            ..t
        };
        self.edit_settings(|s| {
            upsert(&mut s.load_tests, t.clone(), |t| t.id);
            Ok(())
        })?;
        Ok(t)
    }

    pub async fn delete_load_test(&self, id: Id) -> Result<(), EngineError> {
        let ws = self.workspace_of().await?.0;
        self.edit_settings(|s| remove(&mut s.load_tests, id, |t| (t.id, t.workspace_id), ws))
    }

    /// Monitors of this workspace.
    pub fn monitors(&self) -> Vec<Monitor> {
        let ws = self.cookies.workspace_id();
        let monitors = self.user_settings().monitors;
        monitors
            .into_iter()
            .filter(|m| Some(m.workspace_id) == ws)
            .collect()
    }

    /// Monitors of every workspace, for the scheduler.
    pub fn all_monitors(&self) -> Vec<Monitor> {
        self.user_settings().monitors
    }

    /// Adds `m` to this workspace, or replaces the monitor with its id; the schedule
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
        self.edit_settings(|s| {
            upsert(&mut s.monitors, m.clone(), |m| m.id);
            Ok(())
        })?;
        Ok(m)
    }

    pub async fn delete_monitor(&self, id: Id) -> Result<(), EngineError> {
        let ws = self.workspace_of().await?.0;
        self.edit_settings(|s| remove(&mut s.monitors, id, |m| (m.id, m.workspace_id), ws))
    }

    /// Holds back failure alerts of monitor `id` until `until_unix_ms`.
    pub async fn mute_monitor(&self, id: Id, until_unix_ms: u64) -> Result<(), EngineError> {
        let ws = self.workspace_of().await?.0;
        self.edit_settings(|s| {
            let m = s
                .monitors
                .iter_mut()
                .find(|m| m.id == id && m.workspace_id == ws);
            m.ok_or_else(|| not_found(id))?.mute_until_ms = Some(until_unix_ms);
            Ok(())
        })
    }

    /// Id and root of the open workspace.
    async fn workspace_of(&self) -> Result<(Id, String), EngineError> {
        let s = self.session().await?;
        Ok((s.workspace.id, path_str(&s.root)))
    }

    /// Applies `edit` to the latest settings and writes them; on `Err` nothing is written.
    /// A change made by someone else in between is picked up and `edit` runs again.
    fn edit_settings(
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

/// Replaces the entry with `item`'s id in place, else appends it.
fn upsert<T>(list: &mut Vec<T>, item: T, id: fn(&T) -> Id) {
    match list.iter_mut().find(|t| id(t) == id(&item)) {
        Some(slot) => *slot = item,
        None => list.push(item),
    }
}

/// Removes entry `id` of workspace `ws`; `saved.not_found` when there is none.
fn remove<T>(
    list: &mut Vec<T>,
    id: Id,
    key: fn(&T) -> (Id, Id),
    ws: Id,
) -> Result<(), EngineError> {
    let at = list.iter().position(|t| key(t) == (id, ws));
    list.remove(at.ok_or_else(|| not_found(id))?);
    Ok(())
}
