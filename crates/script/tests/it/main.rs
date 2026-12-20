//! Integration tests of `sendrook-script`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-script --test it <file>::`.

#[path = "../pm_support/mod.rs"]
mod pm_support;
#[path = "../script_support/mod.rs"]
mod script_support;

#[path = "../expect.rs"]
mod expect;
#[path = "../host_wait.rs"]
mod host_wait;
#[path = "../limits.rs"]
mod limits;
#[path = "../pm_api.rs"]
mod pm_api;
#[path = "../post_request_read_only.rs"]
mod post_request_read_only;
#[path = "../runtime.rs"]
mod runtime;
#[path = "../scripts_types.rs"]
mod scripts_types;
