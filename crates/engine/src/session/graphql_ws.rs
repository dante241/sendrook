//! The graphql-ws (graphql-transport-ws and legacy graphql-ws) client state machine: pure, no IO.
#![allow(dead_code)]

use std::time::Instant;

use sendrook_model::SioEmit;

use super::dialect::Step;
use crate::EngineError;

#[cfg(test)]
mod tests;

/// The state of one session.
#[derive(Debug, Default)]
pub(crate) struct GqlState {
    /// The server agreed to `graphql-ws` (subscriptions-transport-ws).
    legacy: bool,
    /// The interpolated init payload, a JSON object; `None` when empty.
    init_payload: Option<String>,
    /// The operation: JSON `{query, variables?, operationName?}`.
    payload: String,
}

impl GqlState {
    /// A session about to start; the arguments are the fields of the same name.
    pub(crate) fn new(legacy: bool, init_payload: Option<String>, payload: String) -> Self {
        GqlState {
            legacy,
            init_payload,
            payload,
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
