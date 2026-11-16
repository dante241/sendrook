//! One engine per canonical workspace root, all over one [`EngineShared`].

use std::path::Path;
use std::sync::Arc;

use crate::{Engine, EngineError, EngineShared};

pub struct WorkspaceRegistry {
    shared: Arc<EngineShared>,
}

impl WorkspaceRegistry {
    pub fn new(shared: Arc<EngineShared>) -> WorkspaceRegistry {
        WorkspaceRegistry { shared }
    }

    /// The engine of the workspace at `root`, opening it when no window has it open.
    pub async fn open(&self, root: &Path) -> Result<Arc<Engine>, EngineError> {
        let _ = (&self.shared, root);
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Creates a workspace named `name` at `dir` and returns its engine.
    pub async fn create(&self, dir: &Path, name: &str) -> Result<Arc<Engine>, EngineError> {
        let _ = (&self.shared, dir, name);
        Err(EngineError::Internal("not implemented".into()))
    }
}
