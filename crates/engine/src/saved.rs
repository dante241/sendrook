//! Saved load tests kept in user settings, scoped like workspace trust to the engine's
//! workspace id and root (see [`crate::settings::Scope`]).

use sendrook_model::{Id, SavedLoadTest, SavedMock};

use crate::settings::{Scope, in_scope, is, remove, require_name, upsert};
use crate::{Engine, EngineError, load};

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
}

/// Whether saved mock `m` belongs to `scope`.
pub(crate) fn mock_in_scope(m: &SavedMock, scope: &Scope) -> bool {
    in_scope(m, scope)
}

/// Whether saved mock `m` is entry `id` of `scope`.
pub(crate) fn mock_is(m: &SavedMock, id: Id, scope: &Scope) -> bool {
    is(m, id, scope)
}
