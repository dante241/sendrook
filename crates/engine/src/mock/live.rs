//! Live state of a running mock: knobs, random draws and the traffic log.

use sendrook_model::{Id, MockDef, MockEvent, MockHit, MockInfo, MockKnobs};
use tokio::sync::broadcast;

use super::MockState;
use crate::{Engine, EngineError};

/// Knobs, random source and traffic of one running mock.
pub(crate) struct Live {}

impl Live {
    #[expect(dead_code, reason = "called once mocks start")]
    pub(crate) fn new(_def: &MockDef) -> Live {
        Live {}
    }

    pub(crate) fn knobs(&self) -> MockKnobs {
        MockKnobs::default()
    }

    #[expect(dead_code, reason = "called once knobs can change")]
    pub(crate) fn set_knobs(&self, _knobs: MockKnobs) {}

    /// A number in `[0, 1)` deciding error injection.
    #[expect(dead_code, reason = "called once mocks serve")]
    pub(crate) fn draw(&self) -> f64 {
        1.0
    }

    /// Logs `hit` of mock `mock` and sends it on `events`.
    #[expect(dead_code, reason = "called once mocks serve")]
    pub(crate) fn record(&self, _mock: Id, _events: &broadcast::Sender<MockEvent>, _hit: MockHit) {}

    #[expect(dead_code, reason = "called once traffic is kept")]
    pub(crate) fn traffic(&self) -> Vec<MockHit> {
        Vec::new()
    }
}

/// Sends `MockEvent::Changed` for `info`.
#[expect(dead_code, reason = "called once mocks start")]
pub(crate) fn changed(_state: &MockState, _info: MockInfo) {}

impl Engine {
    /// Sets the knobs of running mock `id`.
    pub async fn mock_update(&self, id: Id, _knobs: MockKnobs) -> Result<MockInfo, EngineError> {
        Err(EngineError::MockNotFound { id })
    }

    /// Traffic log of running mock `id`, oldest first.
    pub fn mock_traffic(&self, id: Id) -> Result<Vec<MockHit>, EngineError> {
        Err(EngineError::MockNotFound { id })
    }

    /// Traffic and changes of every mock of this engine.
    pub fn subscribe_mocks(&self) -> broadcast::Receiver<MockEvent> {
        self.mocks.events.subscribe()
    }
}
