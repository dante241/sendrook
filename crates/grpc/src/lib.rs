//! gRPC client of Sendrook: descriptors from `.proto` files or server reflection,
//! dynamic messages as proto3 JSON, and calls over `sendrook-http` HTTP/2 connections.
//! Items are used through their module path; nothing is re-exported here.

pub mod call;
pub mod channel;
pub mod codec;
pub mod error;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod json;
pub mod proto;
pub mod reflection;
pub mod services;
pub mod skeleton;
pub mod status;
