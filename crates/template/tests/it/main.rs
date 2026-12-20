//! Integration tests of `sendrook-template`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-template --test it <file>::`.

#[path = "../auth_fields.rs"]
mod auth_fields;
#[path = "../fixture.rs"]
mod fixture;
#[path = "../template.rs"]
mod template;
