//! Sendrook as a local MCP server: its per-machine settings, status, activity log
//! entries and the permission ask shown before a send.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Extra, RequestKind};

/// Port the MCP server listens on when the settings name none.
pub const MCP_SERVER_DEFAULT_PORT: u16 = 7731;

/// Lowest port the MCP server may listen on.
pub const MCP_SERVER_PORT_MIN: u16 = 1024;

fn default_port() -> u16 {
    MCP_SERVER_DEFAULT_PORT
}

/// `UserSettings.mcp_server`: off by default, on `127.0.0.1:<port>` when enabled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpServerSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for McpServerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: MCP_SERVER_DEFAULT_PORT,
            extra: Extra::new(),
        }
    }
}

impl McpServerSettings {
    /// Nothing differs from the default (the settings file then has no `mcp_server` key).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Whether the MCP server listens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum McpServerState {
    Off,
    Running,
    Error,
}

/// The MCP server as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpServerStatus {
    pub state: McpServerState,
    /// The port of the settings.
    pub port: u16,
    /// `127.0.0.1:<bound port>` while running.
    pub addr: Option<String>,
    /// Name of the last client seen.
    pub client: Option<String>,
    /// Why the server is in `Error`.
    pub error: Option<Diagnostic>,
}

/// How one tool call ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum McpOutcome {
    Ok,
    Denied,
    Timeout,
    Cancelled,
    Error,
}

/// One tool call in the activity log (kept in memory only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpActivity {
    pub seq: u64,
    pub at_ms: u64,
    pub client: String,
    pub tool: String,
    pub workspace: Option<String>,
    pub request: Option<String>,
    pub outcome: McpOutcome,
    /// Error code when the call failed.
    pub code: Option<String>,
    /// HTTP status of a send.
    pub status: Option<u16>,
    pub elapsed_ms: u64,
    /// The call came from the in-app assistant.
    #[serde(default)]
    pub in_app: bool,
}

/// A client asks to send a request; the user allows or denies it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpAsk {
    pub id: String,
    pub client: String,
    pub workspace: String,
    pub request_name: String,
    pub method: Option<String>,
    pub kind: RequestKind,
    pub environment: Option<String>,
    /// The masked request as text.
    pub snippet: String,
    /// The draft differs from the saved request.
    pub unsaved: bool,
    /// The ask came from the in-app assistant.
    #[serde(default)]
    pub in_app: bool,
}

/// The ask `id` no longer waits for an answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct McpAskClosed {
    pub id: String,
}

#[cfg(test)]
mod tests;
