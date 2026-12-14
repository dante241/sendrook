//! gRPC requests in Insomnia imports, black-box through `sendrook_import::parse`.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m7b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-18.a | `interop::ac18_a_insomnia_v4_grpc_request` |
//! | AC-18.b | `interop::ac18_b_insomnia_v5_greq` |
//! | AC-18.c | `interop::ac18_c_proto_file_warned_not_skipped` |
//! | AC-18.d | `interop::ac18_d_disabled_metadata_is_a_disabled_header` |
//! | AC-18.e–f | `sendrook-engine` `m7b::interop` |

mod interop;
