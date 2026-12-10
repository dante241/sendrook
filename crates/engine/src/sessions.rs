//! One engine per canonical workspace root, all over one [`EngineShared`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError, Weak};

use sendrook_model::{WorkspaceSnapshot, WorkspaceTemplate};
use tokio::sync::Mutex;

use crate::{CreateOptions, Engine, EngineError, EngineShared, root_of};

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

    /// The engine of the workspace at `root`, opening it when no window has it open;
    /// the load snapshot only when this call opened it (`None` for a live root).
    pub async fn open(
        &self,
        root: &Path,
    ) -> Result<(Arc<Engine>, Option<WorkspaceSnapshot>), EngineError> {
        let root = self.canonical(root).await?;
        let slot = self.slot(&root);
        let mut slot = slot.lock().await;
        if let Some(engine) = slot.upgrade() {
            return Ok((engine, None));
        }
        let engine = Engine::with_shared(self.shared.clone());
        let snapshot = engine.open_workspace(&root).await?;
        // A new session restores only the `main` window.
        engine.prune_windows.store(true, Ordering::Relaxed);
        let engine = Arc::new(engine);
        *slot = Arc::downgrade(&engine);
        Ok((engine, Some(snapshot)))
    }

    /// Creates a workspace named `name` at `dir` from `template` with `options`; returns
    /// its engine and the created snapshot.
    pub async fn create(
        &self,
        dir: &Path,
        name: &str,
        template: WorkspaceTemplate,
        options: CreateOptions,
    ) -> Result<(Arc<Engine>, WorkspaceSnapshot), EngineError> {
        let engine = Engine::with_shared(self.shared.clone());
        let snapshot = engine
            .create_workspace_with(dir, name, template, options)
            .await?;
        let root = self.canonical(dir).await?;
        let slot = self.slot(&root);
        let mut slot = slot.lock().await;
        if let Some(open) = slot.upgrade() {
            return Ok((open, snapshot));
        }
        let engine = Arc::new(engine);
        *slot = Arc::downgrade(&engine);
        Ok((engine, snapshot))
    }

    /// Whether a window has the workspace at `path` open (an engine of its root is alive).
    pub fn is_live(&self, path: &Path) -> bool {
        self.live(&root_of(path)).is_some()
    }

    /// The live engine of canonical `root`; one still opening counts as not live.
    pub(crate) fn live(&self, root: &Path) -> Option<Arc<Engine>> {
        let roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        roots.get(root)?.try_lock().ok()?.upgrade()
    }

    /// Canonical roots with a live engine; ones still opening count as not live.
    pub(crate) fn live_roots(&self) -> Vec<PathBuf> {
        let roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        roots
            .iter()
            .filter(|(_, slot)| slot.try_lock().is_ok_and(|w| w.strong_count() > 0))
            .map(|(root, _)| root.clone())
            .collect()
    }

    /// Files the engine of canonical root `from` under `to`, where its folder moved.
    pub(crate) fn rekey(&self, from: &Path, to: PathBuf) {
        let mut roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = roots.remove(from) {
            roots.insert(to, slot);
        }
    }

    pub(crate) fn shared(&self) -> &Arc<EngineShared> {
        &self.shared
    }

    /// `root` resolved through symlinks (as given when it does not resolve, so opening
    /// it reports the real error).
    pub(crate) async fn canonical(&self, root: &Path) -> Result<PathBuf, EngineError> {
        let path = root.to_path_buf();
        self.shared
            .runtime
            .handle
            .spawn_blocking(move || root_of(&path))
            .await
            .map_err(|e| EngineError::Internal(e.to_string()))
    }

    /// The slot of `root`, dropping slots whose engine is gone and nobody is opening.
    pub(crate) fn slot(&self, root: &Path) -> Slot {
        let mut roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        roots.retain(|_, s| {
            Arc::strong_count(s) > 1 || s.try_lock().is_ok_and(|w| w.strong_count() > 0)
        });
        roots.entry(root.to_path_buf()).or_default().clone()
    }
}
