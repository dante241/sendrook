//! The server as the app runs it: settings → listener lifecycle, status, the access
//! token and the in-memory activity log.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use sendrook_engine::EngineError;
use sendrook_mcp::server::Tools;
use sendrook_model::{
    MCP_SERVER_DEFAULT_PORT, McpActivity, McpServerSettings, McpServerState, McpServerStatus,
};
use sendrook_storage::SecretStore;
use tokio::sync::broadcast;

use crate::ACTIVITY_MAX;

/// The last [`ACTIVITY_MAX`] tool calls, newest last; never written to disk.
pub struct Activity {
    entries: Mutex<VecDeque<McpActivity>>,
    next_seq: Mutex<u64>,
    tx: broadcast::Sender<McpActivity>,
}

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

impl Activity {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(ACTIVITY_MAX)),
            next_seq: Mutex::new(0),
            tx: broadcast::channel(ACTIVITY_MAX).0,
        }
    }

    /// Appends `entry` with the next sequence number and tells the subscribers.
    pub fn record(&self, entry: McpActivity) {
        todo!()
    }

    pub fn list(&self) -> Vec<McpActivity> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<McpActivity> {
        self.tx.subscribe()
    }
}

/// What the server tells the app as it happens.
#[derive(Debug, Clone, PartialEq)]
pub enum McpServerEvent {
    Status(McpServerStatus),
    Activity(McpActivity),
}

/// The local MCP server: starts, restarts and stops its listener as the settings change.
pub struct McpServer {
    tools: Arc<dyn Tools>,
    secrets: Arc<dyn SecretStore>,
    activity: Arc<Activity>,
    status: Mutex<McpServerStatus>,
    events: broadcast::Sender<McpServerEvent>,
}

impl McpServer {
    pub fn new(
        tools: Arc<dyn Tools>,
        secrets: Arc<dyn SecretStore>,
        activity: Arc<Activity>,
    ) -> Arc<Self> {
        Arc::new(Self {
            tools,
            secrets,
            activity,
            status: Mutex::new(McpServerStatus {
                state: McpServerState::Off,
                port: MCP_SERVER_DEFAULT_PORT,
                addr: None,
                client: None,
                error: None,
            }),
            events: broadcast::channel(ACTIVITY_MAX).0,
        })
    }

    /// Starts, restarts or stops the listener to match `settings`; `port_override`
    /// replaces the settings port.
    pub async fn apply(
        &self,
        settings: &McpServerSettings,
        port_override: Option<u16>,
    ) -> McpServerStatus {
        todo!()
    }

    /// Stops the listener and returns once its accept task has ended.
    pub async fn stop(&self) {
        todo!()
    }

    pub fn status(&self) -> McpServerStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn activity(&self) -> Vec<McpActivity> {
        self.activity.list()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<McpServerEvent> {
        self.events.subscribe()
    }

    /// The access token clients send as Bearer.
    pub async fn token(&self) -> Result<String, EngineError> {
        todo!()
    }

    /// Replaces the access token; clients holding the old one are rejected.
    pub async fn reset_token(&self) -> Result<String, EngineError> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
