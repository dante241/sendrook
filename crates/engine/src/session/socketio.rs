//! The Socket.IO (Engine.IO 4) client state machine: pure, no IO.
#![allow(dead_code)]

use std::time::{Duration, Instant};

use sendrook_model::SioEmit;

use super::dialect::Step;
use crate::EngineError;

#[cfg(test)]
mod tests;

/// The state of one session.
#[derive(Debug, Default)]
pub(crate) struct SioState {
    /// The namespace to CONNECT: `/` or `/<name>`.
    namespace: String,
    /// The interpolated auth payload, a JSON object; `None` when empty.
    auth: Option<String>,
    /// How long to wait for the open packet and the CONNECT answer.
    connect_wait: Duration,
}

impl SioState {
    /// A session about to start; the arguments are the fields of the same name.
    pub(crate) fn new(namespace: String, auth: Option<String>, connect_wait: Duration) -> Self {
        SioState {
            namespace,
            auth,
            connect_wait,
        }
    }

    /// After the WebSocket opened.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        let _ = now;
        Step::default()
    }

    pub(crate) fn on_text(&mut self, text: &str, now: Instant) -> Step {
        let _ = (text, now);
        Step::default()
    }

    pub(crate) fn on_binary(&mut self, data: &[u8], now: Instant) -> Step {
        let _ = (data, now);
        Step::default()
    }

    pub(crate) fn on_emit(&mut self, emit: &SioEmit, now: Instant) -> Result<Step, EngineError> {
        let _ = (emit, now);
        Ok(Step::default())
    }

    /// After the WebSocket closed.
    pub(crate) fn on_close(&mut self) -> Step {
        Step::default()
    }

    /// At [`Self::deadline`].
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        let _ = now;
        Step::default()
    }

    /// When `on_tick` is next due.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        None
    }
}
