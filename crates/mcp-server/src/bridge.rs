//! The CLI side: the stdio bridge to the running app, its probe, the stdio server for a
//! single workspace, and the ports that server uses.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_mcp::server::{BoxFuture, Tools};

use crate::tools::{Decision, PermissionAsk, PermissionAsker, Workspaces};

/// Forwards stdin lines to the app's server on `port` and writes its answers to stdout.
pub fn bridge_blocking(
    port: u16,
    token: &str,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<(), EngineError> {
    todo!()
}

/// Checks that the app's server answers on `port` and accepts `token`.
pub fn probe_blocking(port: u16, token: &str) -> Result<(), EngineError> {
    todo!()
}

/// Serves `tools` over stdio until `input` ends.
pub fn serve_stdio_blocking(
    tools: Arc<dyn Tools>,
    input: impl BufRead + Send,
    output: impl Write + Send,
) -> std::io::Result<()> {
    todo!()
}

/// An asker with no one to ask: every send is `Unavailable`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoAsker;

impl PermissionAsker for NoAsker {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        Box::pin(async { Decision::Unavailable })
    }
}

/// The one workspace the CLI opened, with its engine.
pub struct OneWorkspace {
    root: PathBuf,
    engine: Arc<Engine>,
}

impl OneWorkspace {
    pub fn new(root: PathBuf, engine: Arc<Engine>) -> Self {
        Self { root, engine }
    }
}

impl Workspaces for OneWorkspace {
    fn trusted(&self) -> Vec<PathBuf> {
        todo!()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
