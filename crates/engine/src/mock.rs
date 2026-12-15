//! Local mock servers of the workspace: start, stop and list them. Every mock listens
//! on `127.0.0.1` only.

mod examples;
mod live;
mod reload;
mod saved;
mod serve;
mod source;

use std::sync::{Arc, Mutex, PoisonError, RwLock};

use sendrook_model::{Diagnostic, MockDef, MockEvent, MockInfo};
use sendrook_spec::mock::MockTable;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::{CancellationToken, Engine, EngineError};

/// Mocks of one engine and their event channel.
pub(crate) struct MockState {
    /// In start order.
    #[expect(dead_code, reason = "read once mocks start")]
    pub(crate) running: Mutex<Vec<Arc<Running>>>,
    pub(crate) events: broadcast::Sender<MockEvent>,
    #[expect(dead_code, reason = "read once mocks reload")]
    pub(crate) reload: reload::Reload,
}

impl Default for MockState {
    fn default() -> Self {
        MockState {
            running: Mutex::default(),
            events: broadcast::channel(1024).0,
            reload: reload::Reload::default(),
        }
    }
}

/// A started mock.
#[expect(dead_code, reason = "constructed once mocks start")]
pub(crate) struct Running {
    pub(crate) def: MockDef,
    /// The bound port.
    pub(crate) port: u16,
    pub(crate) live: Arc<live::Live>,
    pub(crate) table: RwLock<Arc<MockTable>>,
    /// Why the last reload failed.
    pub(crate) error: Mutex<Option<Diagnostic>>,
    pub(crate) warnings: Mutex<Vec<Diagnostic>>,
    pub(crate) stop: CancellationToken,
    pub(crate) task: Mutex<Option<JoinHandle<()>>>,
}

impl Running {
    #[expect(dead_code, reason = "called once mocks start")]
    pub(crate) fn info(&self) -> MockInfo {
        let table = Arc::clone(&self.table.read().unwrap_or_else(PoisonError::into_inner));
        MockInfo {
            id: self.def.id,
            name: self.def.name.clone(),
            source: self.def.source.clone(),
            port: self.port,
            url: format!("http://127.0.0.1:{}", self.port),
            running: true,
            knobs: self.live.knobs(),
            operations: table.operations(),
            examples: table.examples(),
            error: self
                .error
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            warnings: self
                .warnings
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }
}

impl Engine {
    /// Starts a mock of `def` on `127.0.0.1`.
    pub async fn mock_start(&self, def: MockDef) -> Result<MockInfo, EngineError> {
        Err(EngineError::MockNotFound { id: def.id })
    }

    /// [`Engine::mock_start`] for sync callers (CLI).
    pub fn mock_start_blocking(&self, def: MockDef) -> Result<MockInfo, EngineError> {
        Err(EngineError::MockNotFound { id: def.id })
    }

    /// Stops mock `id`; `false` when it was not running.
    pub async fn mock_stop(&self, _id: sendrook_model::Id) -> Result<bool, EngineError> {
        Ok(false)
    }

    /// Stops every mock of this engine.
    pub fn mock_stop_all(&self) {}

    /// Running mocks, in start order.
    pub fn mock_list(&self) -> Vec<MockInfo> {
        Vec::new()
    }
}
