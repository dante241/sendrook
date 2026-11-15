//! Reloads the open workspace when its files change outside the app.

use std::path::Path;

use sendrook_model::WorkspaceEvent;
use tokio::sync::broadcast;

use crate::Engine;

/// Keeps the watcher of the open workspace alive; dropping it stops watching.
#[allow(dead_code, reason = "created once watching is wired")]
#[derive(Debug)]
pub(crate) struct WatchHandle {}

/// Starts watching `root`; `None` when watching is unavailable.
pub(crate) fn start(_engine: &Engine, _root: &Path) -> Option<WatchHandle> {
    None
}

impl Engine {
    /// Workspace changes detected on disk.
    pub fn subscribe(&self) -> broadcast::Receiver<WorkspaceEvent> {
        self.events.subscribe()
    }
}
