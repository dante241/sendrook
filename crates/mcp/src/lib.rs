//! MCP of Sendrook: the client (stdio and Streamable HTTP transports, JSON-RPC
//! session: handshake, list, call) and the server dispatcher. Items are used through
//! their module path.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod client;
pub mod error;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod http;
pub mod server;
pub mod stdio;
pub mod transport;
