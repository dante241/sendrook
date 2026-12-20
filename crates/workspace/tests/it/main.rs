//! Integration tests of `sendrook-workspace`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-workspace --test it <file>::`.

#[path = "../common/mod.rs"]
mod common;

#[path = "../acceptance_extra.rs"]
mod acceptance_extra;
#[path = "../descriptions.rs"]
mod descriptions;
#[path = "../examples.rs"]
mod examples;
#[path = "../local_state.rs"]
mod local_state;
#[path = "../roundtrip_prop.rs"]
mod roundtrip_prop;
#[path = "../save_faults.rs"]
mod save_faults;
#[path = "../scripts_store.rs"]
mod scripts_store;
#[path = "../secrets_auth.rs"]
mod secrets_auth;
#[path = "../vars.rs"]
mod vars;
#[path = "../watch.rs"]
mod watch;
#[path = "../workspace_fs.rs"]
mod workspace_fs;
