//! GraphQL and realtime acceptance of the CLI, black-box through the `sendrook` binary:
//! `sendrook send` posts a GraphQL request and refuses WebSocket / SSE requests.
//! Fixture: `support.rs`.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m7a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-04.f | `send::ac04_f_cli_send_graphql_posts_the_wire_body` |
//! | AC-15.d | `send::ac15_d_cli_send_realtime_is_kind_unsupported` |

mod send;
mod support;
