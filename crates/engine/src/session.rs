//! Live WebSocket and SSE sessions of request tabs.

use sendrook_model::{Id, MessageBody, OutgoingMessage, SendContext, SessionEvent};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::{Engine, EngineError};

/// The live sessions of this engine, by tab.
#[derive(Default)]
pub(crate) struct Registry {}

impl Registry {
    /// Ends every live session (another workspace was opened).
    pub(crate) fn close_all(&self) {}
}

/// Sends on and closes one live session.
#[derive(Clone)]
pub struct SessionHandle {}

impl SessionHandle {
    pub async fn send(&self, _m: OutgoingMessage) -> Result<(), EngineError> {
        Err(EngineError::SessionNotOpen)
    }

    pub async fn close(
        &self,
        _code: Option<u16>,
        _reason: Option<String>,
    ) -> Result<(), EngineError> {
        Err(EngineError::SessionNotOpen)
    }
}

impl Engine {
    /// Opens a session for request `id` in tab `tab_id`; its events go to `events`.
    pub async fn open_session(
        &self,
        _tab_id: &str,
        id: Id,
        _ctx: SendContext,
        _events: mpsc::Sender<SessionEvent>,
        _cancel: CancellationToken,
    ) -> Result<SessionHandle, EngineError> {
        let kind = self.request(id).await?.request.kind;
        Err(EngineError::SendKindUnsupported { kind })
    }

    /// Full body of logged message `seq` of tab `tab_id`.
    pub fn session_message(&self, _tab_id: &str, seq: u64) -> Result<MessageBody, EngineError> {
        Err(EngineError::SessionMessageNotFound { seq })
    }

    /// Empties the message log of tab `tab_id`.
    pub fn clear_session_log(&self, _tab_id: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// Ends the live session of tab `tab_id`, if any, and drops its log.
    pub fn forget_session(&self, _tab_id: &str) {}
}
