//! GraphQL and realtime acceptance of the engine, black-box through the public API
//! (`sendrook_model`, `sendrook_workspace`, `sendrook_http`, `Engine`, `sendrook_import`).
//! Fixture (`support.rs`, self-contained): the GraphQL, WebSocket (plain + TLS), CONNECT
//! proxy and SSE servers of the "Fixture chung" and the `proto-api` workspace, open,
//! trusted, with the secret `token` = `tok-7f3a`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–h | `model::ac01_*` |
//! | AC-02.a–e | `workspace::ac02_*` |
//! | AC-03.a–g | `workspace::ac03_*` (AC-03.h: `sendrook-app` `m7a::`) |
//! | AC-04.a–e, g–i | `graphql_send::ac04_*` (AC-04.f: `sendrook-cli` `m7a::`) |
//! | AC-05.a–d | `graphql_send::ac05_*` |
//! | AC-06.a–g | `graphql_schema::ac06_*` (AC-06.h: `sendrook-app` `m7a::`) |
//! | AC-07.a–i | `ws_upgrade::ac07_*` (AC-07.j manual) |
//! | AC-08.a–f | `sse_stream::ac08_*` |
//! | AC-09.a–f | `sse_stream::ac09_*` |
//! | AC-10.a–h | `session_ws::ac10_*` |
//! | AC-11.a–i | `session_ws::ac11_*` (AC-11.j manual) |
//! | AC-12.a–i | `session_sse::ac12_*` |
//! | AC-13.a–g | `session_ws::ac13_*` |
//! | AC-14.a–e | `session_history::ac14_*` |
//! | AC-15.a–c | `kind_skip::ac15_*` (AC-15.d: `sendrook-cli`; AC-15.e: `sendrook-app`) |
//! | AC-17.a–d | `export::ac17_*` |

mod export;
mod graphql_schema;
mod graphql_send;
mod kind_skip;
mod model;
mod session_history;
mod session_sse;
mod session_ws;
mod sse_stream;
mod support;
mod workspace;
mod ws_upgrade;
