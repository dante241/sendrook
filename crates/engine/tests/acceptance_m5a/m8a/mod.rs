//! GraphQL subscription and Socket.IO acceptance of the engine, black-box through the
//! public API (`sendrook_model`, `sendrook_workspace`, `Engine`, `operation_type`) against
//! `sendrook_engine::fixture` and the `dialects-api` workspace of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m8a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–g | `model::ac01_*` (AC-01.h: `sendrook-app` `m8a::`) |
//! | AC-02.a–e, g | `format::ac02_*` (AC-02.f: pins of older suites) |
//! | AC-03.a–e | `kinds::ac03_*` (AC-03.e IPC event, f–g: app / UI; AC-03.h manual) |
//! | AC-04.a–h | `operation::ac04_*` |
//! | AC-05.a–i | `gql_modern::ac05_*` (AC-05.j manual) |
//! | AC-06.a–f | `gql_legacy::ac06_*` |
//! | AC-07.a–h | `gql_errors::ac07_*` |
//! | AC-08.a–e | `handshake::ac08_*` |
//! | AC-09.a–h | `sio_connect::ac09_*` (AC-09.i manual) |
//! | AC-10.a–d | `sio_heartbeat::ac10_*` |
//! | AC-11.a–h | `sio_emit::ac11_*` |
//! | AC-12.a–d | `sio_ack::ac12_*` |
//! | AC-13.a–c | `sio_binary::ac13_*` |
//! | AC-14.a–d | `sio_reconnect::ac14_*` |
//! | AC-15.a–f | `history::ac15_*` |
//! | AC-16.c–f | `skip::ac16_*` (AC-16.a–b: `sendrook-cli` `m8a::`) |
//! | AC-17.a–g | `sendrook-import` `m8a::` |
//! | AC-18.a–c | `interop::ac18_*` |

mod format;
mod gql_errors;
mod gql_legacy;
mod gql_modern;
mod handshake;
mod history;
mod interop;
mod kinds;
mod model;
mod operation;
mod sio_ack;
mod sio_binary;
mod sio_connect;
mod sio_emit;
mod sio_heartbeat;
mod sio_reconnect;
mod skip;
mod support;
