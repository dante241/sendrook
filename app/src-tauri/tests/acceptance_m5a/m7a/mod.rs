//! GraphQL and realtime acceptance of the app through IPC on `MockRuntime`, as the webview
//! does it: request kinds, GraphQL send and introspection, live WebSocket sessions and
//! their `session://<tab>` events. Fixture: `support.rs` (own GraphQL + WebSocket servers,
//! `proto-api` open and trusted in `main`).
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m7a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.h | `graphql::ac01_h_*` |
//! | AC-03.h | `graphql::ac03_h_*` |
//! | AC-04.a, d | `graphql::ac04_*` |
//! | AC-06.a, h | `graphql::ac06_*` |
//! | AC-15.e | `graphql::ac15_e_*` |
//! | AC-18.a–f | `session::ac18_*` |
//! | AC-18.g, h | `graphql::ac18_*` |

mod graphql;
mod session;
mod support;
