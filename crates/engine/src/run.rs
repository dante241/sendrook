//! Collection runner: sends every request of a target in order, per iteration.

use std::path::Path;

use sendrook_model::{RunEvent, RunOptions, RunReport, RunTarget};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

use crate::{CancellationToken, Engine, EngineError};

impl Engine {
    /// Runs `target` with `options`, reporting progress on `progress`.
    pub async fn run_collection(
        &self,
        _target: RunTarget,
        _options: RunOptions,
        _progress: mpsc::Sender<RunEvent>,
        _cancel: CancellationToken,
    ) -> Result<RunReport, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Sync wrapper over [`Engine::run_collection`]; refuses to run inside an async runtime.
    pub fn run_collection_blocking(
        &self,
        target: RunTarget,
        options: RunOptions,
        progress: mpsc::Sender<RunEvent>,
        cancel: CancellationToken,
    ) -> Result<RunReport, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle
            .block_on(self.run_collection(target, options, progress, cancel))
    }

    /// The run target `path` holds: a workspace folder, or a collection, folder or request.
    pub fn open_run_path(&self, _path: &Path) -> Result<RunTarget, EngineError> {
        Err(EngineError::Internal("not implemented".into()))
    }
}
