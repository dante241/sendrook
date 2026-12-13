//! GraphQL and WebSocket requests in imports (AC-16) and the Postman GraphQL round trip
//! (AC-17.a, pure side), black-box through `sendrook_import::{parse, export}`.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m7a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-16.a | `import::ac16_a_postman_graphql_body` |
//! | AC-16.b | `import::ac16_b_bruno_graphql_blocks` |
//! | AC-16.c | `import::ac16_c_insomnia_graphql_mime` |
//! | AC-16.d | `import::ac16_d_insomnia_websocket_request` |
//! | AC-16.e | `import::ac16_e_*` |
//! | AC-17.a | `import::ac17_a_postman_export_round_trips_graphql` |

mod import;
