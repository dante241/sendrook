//! The tools offered to AI apps and the ports they need from the composition root.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

mod read;
mod send;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::RequestKind;
use serde_json::Value;

use crate::service::Activity;

/// The workspaces the tools may reach.
pub trait Workspaces: Send + Sync {
    /// Roots of the trusted workspaces.
    fn trusted(&self) -> Vec<PathBuf>;
    /// The engine of the workspace at `root`.
    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>>;
}

/// What the user is asked before a send.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionAsk {
    pub client: String,
    pub workspace: PathBuf,
    pub request_name: String,
    pub method: Option<String>,
    pub kind: RequestKind,
    pub environment: Option<String>,
    pub snippet: String,
    pub unsaved: bool,
}

/// The user's answer; `Timeout` carries the asker's own limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    Timeout { seconds: u64 },
    Unavailable,
    Busy,
}

/// Asks the user whether a send may go out.
pub trait PermissionAsker: Send + Sync {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision>;
}

/// The tools `list_workspaces`, `list_collections`, `get_request` and `send_request`.
pub struct Toolbox {
    workspaces: Arc<dyn Workspaces>,
    asker: Arc<dyn PermissionAsker>,
    activity: Arc<Activity>,
}

impl Toolbox {
    pub fn new(
        workspaces: Arc<dyn Workspaces>,
        asker: Arc<dyn PermissionAsker>,
        activity: Arc<Activity>,
    ) -> Self {
        Self {
            workspaces,
            asker,
            activity,
        }
    }
}

impl Tools for Toolbox {
    fn list(&self) -> Vec<ToolDef> {
        todo!()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        todo!()
    }
}
