//! Saved load tests kept in user settings, scoped like workspace trust to the engine's
//! workspace id and root (see [`sendrook_engine::settings::Scope`]).

use sendrook_engine::settings::{in_scope, remove, require_name, upsert};
use sendrook_engine::{Engine, EngineError};
use sendrook_model::{Id, SavedLoadTest};

use crate::{spec_config, validate};

/// Saved load tests of this workspace.
pub(crate) fn load_tests(engine: &Engine) -> Vec<SavedLoadTest> {
    let Some(scope) = engine.saved_scope() else {
        return Vec::new();
    };
    let tests = engine.user_settings().load_tests;
    tests.into_iter().filter(|t| in_scope(t, &scope)).collect()
}

/// Adds `t` to this workspace, or replaces its saved test with that id; the spec must
/// parse and be usable.
pub(crate) async fn save_load_test(
    engine: &Engine,
    t: SavedLoadTest,
) -> Result<SavedLoadTest, EngineError> {
    require_name(&t.name)?;
    validate(&spec_config(&t.spec)?)?;
    let (workspace_id, root) = engine.workspace_of().await?;
    let t = SavedLoadTest {
        workspace_id,
        root,
        ..t
    };
    let mut stored = t.clone();
    engine.edit_settings(|s| {
        stored = upsert(&mut s.load_tests, t.clone());
        Ok(())
    })?;
    Ok(stored)
}

pub(crate) async fn delete_load_test(engine: &Engine, id: Id) -> Result<(), EngineError> {
    let scope = engine.workspace_of().await?;
    engine.edit_settings(|s| remove(&mut s.load_tests, id, &scope))
}
