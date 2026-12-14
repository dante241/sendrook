//! The transport an MCP client speaks JSON-RPC over.

use std::future::Future;

use sendrook_model::McpEra;

use crate::error::McpError;

/// Longest message a transport takes from a server (a stdout line, a JSON answer, an
/// event of a stream).
pub const MAX_MESSAGE_BYTES: u64 = 16 * 1024 * 1024;

/// Sends JSON-RPC messages; what the server sends back arrives as [`Incoming`] on the
/// receiver created together with the transport.
pub trait Transport: Send {
    /// Sends one message; an answer arrives later as [`Incoming`].
    fn send(&mut self, msg: serde_json::Value)
    -> impl Future<Output = Result<(), McpError>> + Send;
    /// The era and version agreed by the handshake (HTTP sends it as a header).
    fn set_protocol(&mut self, era: McpEra, version: &str);
    /// Ends the session: stdin closes, or the HTTP session is deleted.
    fn close(&mut self) -> impl Future<Output = ()> + Send;
}

/// What a transport receives from the server.
#[derive(Debug)]
pub enum Incoming {
    /// One JSON-RPC message and its text as received.
    Message {
        value: serde_json::Value,
        raw: String,
    },
    /// A diagnostic line of a stdio server.
    Stderr(String),
    /// Request `id` failed in the transport (an HTTP error status, a message above
    /// [`MAX_MESSAGE_BYTES`], a failed `POST`); `None`: every pending request did.
    Failed { id: Option<u64>, error: McpError },
    /// The server dropped the HTTP session.
    SessionExpired,
    /// The server is gone; `code` is its exit code when known.
    Closed { code: Option<i32> },
}
