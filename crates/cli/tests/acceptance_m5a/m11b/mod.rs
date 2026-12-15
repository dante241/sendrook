//! M11B acceptance of the CLI: `sendrook send` and `sendrook run` on a workspace whose
//! request uses plugin auth, black-box through the binary (fixture in `cli.rs`).
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m11b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-24.a–c | `cli::ac24_*` |

mod cli;
