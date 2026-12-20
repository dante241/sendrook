//! Integration tests of `sendrook-auth`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-auth --test it <file>::`.

#[path = "../basic.rs"]
mod basic;
#[path = "../digest.rs"]
mod digest;
#[path = "../jwt.rs"]
mod jwt;
#[path = "../oauth1.rs"]
mod oauth1;
#[path = "../oauth2.rs"]
mod oauth2;
#[path = "../sigv4.rs"]
mod sigv4;
