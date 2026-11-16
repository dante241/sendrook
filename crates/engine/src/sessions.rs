//! One engine per canonical workspace root, all over one [`EngineShared`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError, Weak};

use sendrook_model::WorkspaceTemplate;
use tokio::sync::Mutex;

use crate::{Engine, EngineError, EngineShared, root_of};

/// The engine of one root; locked while it opens, so concurrent opens share it.
type Slot = Arc<Mutex<Weak<Engine>>>;

pub struct WorkspaceRegistry {
    shared: Arc<EngineShared>,
    /// Canonical root → its engine; held weakly, so dropping every handle ends the session.
    roots: std::sync::Mutex<HashMap<PathBuf, Slot>>,
}

impl WorkspaceRegistry {
    pub fn new(shared: Arc<EngineShared>) -> WorkspaceRegistry {
        WorkspaceRegistry {
            shared,
            roots: std::sync::Mutex::default(),
        }
    }

    /// The engine of the workspace at `root`, opening it when no window has it open.
    pub async fn open(&self, root: &Path) -> Result<Arc<Engine>, EngineError> {
        let root = self.canonical(root).await?;
        let slot = self.slot(&root);
        let mut slot = slot.lock().await;
        if let Some(engine) = slot.upgrade() {
            return Ok(engine);
        }
        let engine = Engine::with_shared(self.shared.clone());
        engine.open_workspace(&root).await?;
        // A new session restores only the `main` window (D41).
        engine.prune_windows.store(true, Ordering::Relaxed);
        let engine = Arc::new(engine);
        *slot = Arc::downgrade(&engine);
        Ok(engine)
    }

    /// Creates a workspace named `name` at `dir` and returns its engine.
    pub async fn create(&self, dir: &Path, name: &str) -> Result<Arc<Engine>, EngineError> {
        let engine = Engine::with_shared(self.shared.clone());
        engine
            .create_workspace(dir, name, WorkspaceTemplate::Empty)
            .await?;
        let root = self.canonical(dir).await?;
        let slot = self.slot(&root);
        let mut slot = slot.lock().await;
        if let Some(open) = slot.upgrade() {
            return Ok(open);
        }
        let engine = Arc::new(engine);
        *slot = Arc::downgrade(&engine);
        Ok(engine)
    }

    /// `root` resolved through symlinks (as given when it does not resolve, so opening
    /// it reports the real error).
    async fn canonical(&self, root: &Path) -> Result<PathBuf, EngineError> {
        let path = root.to_path_buf();
        self.shared
            .runtime
            .handle
            .spawn_blocking(move || root_of(&path))
            .await
            .map_err(|e| EngineError::Internal(e.to_string()))
    }

    /// The slot of `root`, dropping slots whose engine is gone and nobody is opening.
    fn slot(&self, root: &Path) -> Slot {
        let mut roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        roots.retain(|_, s| {
            Arc::strong_count(s) > 1 || s.try_lock().is_ok_and(|w| w.strong_count() > 0)
        });
        roots.entry(root.to_path_buf()).or_default().clone()
    }
}
