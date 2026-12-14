//! The seam between a live WebSocket and the protocol spoken over it: a dialect
//! turns frames and emits into frames to write, log rows and session events.
#![allow(dead_code)]

use sendrook_model::{CloseBy, MessageDir, MessageKind};

use super::graphql_ws::GqlState;
use super::socketio::SioState;

/// The protocol over a session's WebSocket.
pub(crate) enum Dialect {
    /// Frames as they are.
    Plain,
    Socketio(SioState),
    GraphqlWs(GqlState),
}

/// What one input to a dialect produced.
#[derive(Debug, Default)]
pub(crate) struct Step {
    pub out: Vec<WsOut>,
    pub rows: Vec<Row>,
    pub event: Option<DialectEvent>,
}

/// A frame to write on the WebSocket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WsOut {
    Text(String),
    Close(u16, String),
}

/// One message log row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub dir: MessageDir,
    pub kind: MessageKind,
    pub preview: String,
    /// The frame or packet as sent or received.
    pub raw: String,
    pub event: Option<String>,
    pub ack_id: Option<u64>,
    pub op_id: Option<String>,
}

/// A change of the session's state.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DialectEvent {
    /// The protocol handshake completed.
    Open { sid: Option<String> },
    /// The protocol ended the session; `reconnect` when it may be reopened.
    End { by: CloseBy, reconnect: bool },
}
