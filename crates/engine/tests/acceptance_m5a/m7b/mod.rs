//! gRPC and MCP acceptance of the engine, black-box through the public API
//! (`sendrook_model`, `sendrook_workspace`, `sendrook_http::h2_connect`, `Engine`) against
//! the shared fixtures (`sendrook_grpc::fixture`, `sendrook_mcp::fixture`) and the
//! `rpc-api` workspace of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–g | `model::ac01_*` (AC-01.h: `sendrook-app` `m7b::`) |
//! | AC-02.a–d | `format::ac02_*` |
//! | AC-03.a–e | `kinds::ac03_*` (AC-03.e IPC event, f–g: app / UI; AC-03.h manual) |
//! | AC-04.a–h | `grpc_transport::ac04_*` (AC-04.i manual) |
//! | AC-05.a–e | `grpc_services::ac05_*` |
//! | AC-06.a–e | `grpc_proto::ac06_*` (AC-06.f manual) |
//! | AC-07.a–k | `grpc_unary::ac07_*` |
//! | AC-08.a–g | `grpc_stream::ac08_*` |
//! | AC-09.a–e | `grpc_status::ac09_*` |
//! | AC-10.a–d | `grpc_services::ac10_*` |
//! | AC-11.a–e | `grpc_history::ac11_*` |
//! | AC-12.a–j | `mcp_stdio::ac12_*` (AC-12.k manual; AC-12.l message: `sendrook-app`) |
//! | AC-13.a–k | `mcp_eras::ac13_*` |
//! | AC-14.a–k | `mcp_calls::ac14_*` |
//! | AC-15.a–h | `mcp_notify::ac15_*` |
//! | AC-16.a–f | `mcp_log::ac16_*` |
//! | AC-17.j | `interop::ac17_j_*` (AC-17.a–j CLI: `sendrook-cli` `m7b::`) |
//! | AC-18.e–f | `interop::ac18_*` (AC-18.a–d: `sendrook-import` `m7b::`) |

mod format;
mod grpc_history;
mod grpc_proto;
mod grpc_services;
mod grpc_status;
mod grpc_stream;
mod grpc_transport;
mod grpc_unary;
mod interop;
mod kinds;
mod mcp_calls;
mod mcp_eras;
mod mcp_log;
mod mcp_notify;
mod mcp_stdio;
mod model;
mod support;
