//! The MCP server side of the protocol: JSON-RPC dispatch of one server over
//! Streamable HTTP requests (`answer_http`) and newline-delimited stdio
//! (`serve_lines`). Host, origin, token and size checks belong to the caller.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

mod legacy;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use bytes::Bytes;
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

/// Protocol versions the server speaks, newest first.
pub const SUPPORTED_VERSIONS: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];
/// Most legacy sessions kept at once.
pub const MAX_SESSIONS: usize = 32;
/// How long a client may cache `tools/list`, in milliseconds.
pub const LIST_TTL_MS: u64 = 60_000;

/// A boxed `Send` future, so implementers of [`Tools`] need no futures crate.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One tool as `tools/list` describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub title: String,
    pub description: String,
    pub input_schema: Value,
    pub output_schema: Value,
    pub annotations: Value,
}

/// What a tool call answers: the structured content and whether it is an error.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub structured: Value,
    pub is_error: bool,
}

/// A call the dispatcher answers with JSON-RPC `-32602`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    UnknownTool(String),
    InvalidParams(String),
}

/// Context of one tool call: who calls and when it stops mattering.
#[derive(Debug, Clone)]
pub struct CallCx {
    pub client: String,
    pub cancel: CancellationToken,
}

/// The tools a server offers.
pub trait Tools: Send + Sync {
    fn list(&self) -> Vec<ToolDef>;
    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>>;
}

/// What the server says about itself in `initialize` and `server/discover`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    pub instructions: Option<String>,
}

/// One HTTP request to the MCP endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpIn {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

/// The answer to an [`HttpIn`]; `client` is the client name seen in the request or in
/// the `initialize` of its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpOut {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub client: Option<String>,
}

/// Answers JSON-RPC messages with the given tools; never sends a request to the client.
pub struct Dispatcher {
    tools: Arc<dyn Tools>,
    info: ServerInfo,
    new_session_id: Box<dyn Fn() -> String + Send + Sync>,
}

impl Dispatcher {
    pub fn new(
        tools: Arc<dyn Tools>,
        info: ServerInfo,
        new_session_id: Box<dyn Fn() -> String + Send + Sync>,
    ) -> Self {
        Self {
            tools,
            info,
            new_session_id,
        }
    }

    /// Answers one HTTP request; the response is always `application/json`.
    pub async fn answer_http(&self, req: HttpIn, cancel: CancellationToken) -> HttpOut {
        todo!()
    }

    /// Serves one session over newline-delimited JSON until `reader` ends or `cancel` fires.
    pub async fn serve_lines<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
        &self,
        reader: R,
        writer: W,
        cancel: CancellationToken,
    ) -> std::io::Result<()> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
