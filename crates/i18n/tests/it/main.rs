//! Integration tests of `sendrook-i18n`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-i18n --test it <file>::`.

#[path = "../parity.rs"]
mod parity;
#[path = "../translator.rs"]
mod translator;
