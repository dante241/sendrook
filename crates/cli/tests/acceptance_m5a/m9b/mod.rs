//! Mock server acceptance of the CLI, black-box through the `sendrook mock` binary:
//! JSON Lines and human output, flags, start errors (exit 2), reloads. HOME and the
//! data folders point into temp dirs; HTTP goes through a small HTTP/1.1 client on
//! `std::net::TcpStream` (`mock.rs`).
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance m9b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-21.a–d | `mock::ac21_*` (AC-21.e: `--test it no_hardcoded::`) |
//! | AC-22.a–g | `mock::ac22_*` |
//! | AC-23.a–c | `mock::ac23_*` |

mod mock;
