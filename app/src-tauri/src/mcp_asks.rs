//! The ports the MCP server tools need from the app: the trusted workspaces among the
//! recent ones, opened through the registry, and the permission questions put to the
//! main windows.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until the permission flow is implemented"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, WorkspaceRegistry};
use sendrook_mcp_server::{BoxFuture, Decision, PermissionAsk, PermissionAsker, Workspaces};

/// The recent workspaces that are trusted, each opened through the app's registry.
pub(crate) struct AppWorkspaces {
    pub(crate) registry: Arc<WorkspaceRegistry>,
    pub(crate) idle: Arc<Engine>,
}

impl Workspaces for AppWorkspaces {
    fn trusted(&self) -> Vec<PathBuf> {
        todo!()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        todo!()
    }
}

/// Puts each permission question to one booted main window at a time and waits up to
/// `ask_timeout` for its answer.
pub(crate) struct AppAsker {
    pub(crate) ask_timeout: Duration,
}

impl AppAsker {
    pub(crate) fn new(ask_timeout: Duration) -> Self {
        Self { ask_timeout }
    }

    /// The answer of window `label` to question `id`; `mcp_server.not_found` when that
    /// window was not asked it.
    pub(crate) fn answer(&self, label: &str, id: &str, allow: bool) -> Result<(), EngineError> {
        todo!()
    }
}

impl PermissionAsker for AppAsker {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        todo!()
    }
}
