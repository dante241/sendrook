//! Socket.IO requests in Insomnia imports, black-box through `sendrook_import::parse`.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m8a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-17.a–g | `interop::ac17_*` |
//! | AC-18.a–c | `sendrook-engine` `m8a::interop` |

mod interop;
