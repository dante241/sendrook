//! Saved load tests and monitors kept in user settings, scoped to the engine's workspace.

use sendrook_model::{Id, Monitor, SavedLoadTest};

use crate::{Engine, EngineError};

fn not_implemented() -> EngineError {
    EngineError::Internal("not implemented".into())
}

impl Engine {
    /// Saved load tests of this workspace.
    pub fn load_tests(&self) -> Vec<SavedLoadTest> {
        Vec::new()
    }

    pub async fn save_load_test(&self, _t: SavedLoadTest) -> Result<SavedLoadTest, EngineError> {
        Err(not_implemented())
    }

    pub async fn delete_load_test(&self, _id: Id) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// Monitors of this workspace.
    pub fn monitors(&self) -> Vec<Monitor> {
        Vec::new()
    }

    /// Monitors of every workspace, for the scheduler.
    pub fn all_monitors(&self) -> Vec<Monitor> {
        Vec::new()
    }

    pub async fn save_monitor(&self, _m: Monitor) -> Result<Monitor, EngineError> {
        Err(not_implemented())
    }

    pub async fn delete_monitor(&self, _id: Id) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// Holds back failure alerts of monitor `id` until `until_unix_ms`.
    pub async fn mute_monitor(&self, _id: Id, _until_unix_ms: u64) -> Result<(), EngineError> {
        Err(not_implemented())
    }
}
