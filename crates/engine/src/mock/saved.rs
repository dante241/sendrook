//! Mocks saved in user settings, per workspace.

use sendrook_model::{Id, MockInfo, MockKnobs, SavedMock};

use crate::{Engine, EngineError};

impl Engine {
    /// Saved mocks of the open workspace.
    pub fn mock_servers(&self) -> Vec<SavedMock> {
        Vec::new()
    }

    /// Saves a mock of spec `spec_path`.
    pub async fn mock_server_create(&self, _spec_path: &str) -> Result<SavedMock, EngineError> {
        Err(EngineError::MockNotFound { id: Id::new() })
    }

    /// Stops saved mock `id` if it runs, then deletes it.
    pub async fn mock_server_delete(&self, id: Id) -> Result<(), EngineError> {
        Err(EngineError::MockNotFound { id })
    }

    /// Starts saved mock `id` on its saved port with its saved knobs.
    pub async fn mock_start_saved(&self, id: Id) -> Result<MockInfo, EngineError> {
        Err(EngineError::MockNotFound { id })
    }

    /// Writes `knobs` to saved mock `id`; `false` when no saved mock has that id.
    #[expect(dead_code, reason = "called once knobs can change")]
    pub(crate) fn save_mock_knobs(&self, _id: Id, _knobs: MockKnobs) -> Result<bool, EngineError> {
        Ok(false)
    }
}
