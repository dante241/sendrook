//! The transport an MCP client speaks JSON-RPC over.

use std::future::Future;

use sendrook_model::McpEra;

use crate::error::McpError;

/// Sends JSON-RPC messages; what the server sends back arrives as [`Incoming`] on the
/// receiver created together with the transport.
pub trait Transport: Send {
    fn send(&mut self, msg: serde_json::Value)
    -> impl Future<Output = Result<(), McpError>> + Send;
    /// The era and version agreed by the handshake (HTTP sends it as a header).
    fn set_protocol(&mut self, era: McpEra, version: &str);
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
    /// An HTTP error answer to the request `id` (`None`: not tied to a request).
    HttpStatus {
        status: u16,
        id: Option<serde_json::Value>,
    },
    /// The server dropped the HTTP session.
    SessionExpired,
    /// The server is gone; `code` is its exit code when known.
    Closed { code: Option<i32> },
}

#[cfg(test)]
#[path = "transport/tests.rs"]
mod tests;
