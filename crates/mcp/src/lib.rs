//! MCP client of Sendrook: stdio and Streamable HTTP transports and the JSON-RPC
//! session (handshake, list, call). Items are used through their module path.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod client;
pub mod error;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod http;
pub mod stdio;
pub mod transport;
