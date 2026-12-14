//! MCP requests: live sessions with list and call, and one-shot calls (CLI).

use sendrook_model::{
    Id, McpCall, McpCallKind, McpCallResult, McpEntry, McpServerInfo, RequestKind, SendContext,
    SessionEvent,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::{Engine, EngineError, SessionHandle};

/// The outcome of a one-shot call ([`Engine::mcp_once`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpOnce {
    pub server: McpServerInfo,
    pub call: McpCall,
    pub result: McpCallResult,
}

fn unsupported() -> EngineError {
    EngineError::SendKindUnsupported {
        kind: RequestKind::Mcp,
    }
}

impl Engine {
    /// The tools, resources or prompts of the MCP session open in tab `tab_id`.
    pub async fn mcp_list(
        &self,
        tab_id: &str,
        kind: McpCallKind,
    ) -> Result<Vec<McpEntry>, EngineError> {
        let client = (self.live_sessions.mcp(tab_id)).ok_or(EngineError::SessionNotOpen)?;
        Ok(client.list(kind).await?)
    }

    /// Runs `call` on the MCP session open in tab `tab_id`.
    pub async fn mcp_call(
        &self,
        _tab_id: &str,
        _call: McpCall,
        _ctx: &SendContext,
        _cancel: CancellationToken,
    ) -> Result<McpCallResult, EngineError> {
        Err(unsupported())
    }

    /// Connects to request `id`'s server, runs its saved call and disconnects.
    pub async fn mcp_once(
        &self,
        _id: Id,
        _ctx: SendContext,
        _cancel: CancellationToken,
    ) -> Result<McpOnce, EngineError> {
        Err(unsupported())
    }
}

/// Opens the MCP session of request `id` in tab `tab`.
pub(crate) async fn open(
    _engine: &Engine,
    _tab: &str,
    _id: Id,
    _ctx: SendContext,
    _events: mpsc::Sender<SessionEvent>,
    _cancel: CancellationToken,
) -> Result<SessionHandle, EngineError> {
    Err(unsupported())
}
