//! SOAP-looking requests in Postman / Insomnia imports, black-box through
//! `sendrook_import::parse`.
//!
//! Run: `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m8b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-22.f | `interop::ac22_f_*` (AC-22.a–e, g: `sendrook-engine` `m8b::interop`) |

mod interop;
