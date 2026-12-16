//! Monitors kept in user settings, scoped to the engine's workspace id and root (see
//! [`sendrook_engine::settings::Scope`]).

use sendrook_engine::settings::{Scope, in_scope, is, not_found, remove, require_name, upsert};
use sendrook_engine::{Engine, EngineError};
use sendrook_model::{Id, Monitor};

use crate::schedule;

/// Monitors of this workspace.
pub(crate) fn monitors(engine: &Engine) -> Vec<Monitor> {
    let Some(scope) = engine.saved_scope() else {
        return Vec::new();
    };
    let monitors = engine.user_settings().monitors;
    monitors
        .into_iter()
        .filter(|m| in_scope(m, &scope))
        .collect()
}

/// Monitors of every workspace, for the scheduler.
pub(crate) fn all_monitors(engine: &Engine) -> Vec<Monitor> {
    engine.user_settings().monitors
}

/// Adds `m` to this workspace, or replaces its monitor with that id; the schedule must
/// be valid.
pub(crate) async fn save_monitor(engine: &Engine, m: Monitor) -> Result<Monitor, EngineError> {
    require_name(&m.name)?;
    schedule::validate(&m.schedule)?;
    let (workspace_id, root) = engine.workspace_of().await?;
    let m = Monitor {
        workspace_id,
        root,
        ..m
    };
    let mut stored = m.clone();
    engine.edit_settings(|s| {
        stored = upsert(&mut s.monitors, m.clone());
        Ok(())
    })?;
    Ok(stored)
}

pub(crate) async fn delete_monitor(engine: &Engine, id: Id) -> Result<(), EngineError> {
    let scope = engine.workspace_of().await?;
    engine.edit_settings(|s| remove(&mut s.monitors, id, &scope))
}

/// Holds back failure alerts of this workspace's monitor `id` until `until_unix_ms`.
pub(crate) async fn mute_monitor(
    engine: &Engine,
    id: Id,
    until_unix_ms: u64,
) -> Result<(), EngineError> {
    let scope = engine.workspace_of().await?;
    mute_in(engine, id, &scope, until_unix_ms)
}

/// Holds back failure alerts of the saved monitor `m`, in whichever workspace it belongs
/// to, until `until_unix_ms`.
pub(crate) fn mute_saved_monitor(
    engine: &Engine,
    m: &Monitor,
    until_unix_ms: u64,
) -> Result<(), EngineError> {
    mute_in(
        engine,
        m.id,
        &(m.workspace_id, m.root.clone()),
        until_unix_ms,
    )
}

fn mute_in(engine: &Engine, id: Id, scope: &Scope, until_unix_ms: u64) -> Result<(), EngineError> {
    engine.edit_settings(|s| {
        let m = s.monitors.iter_mut().find(|m| is(&**m, id, scope));
        m.ok_or_else(|| not_found(id))?.mute_until_ms = Some(until_unix_ms);
        Ok(())
    })
}
