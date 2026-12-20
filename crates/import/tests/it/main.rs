//! Integration tests of `sendrook-import`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-import --test it <file>::`.

#[path = "../bruno_support/mod.rs"]
mod bruno_support;
#[path = "../common/mod.rs"]
mod common;

#[path = "../bruno.rs"]
mod bruno;
#[path = "../bruno_collection.rs"]
mod bruno_collection;
#[path = "../bruno_file_paths.rs"]
mod bruno_file_paths;
#[path = "../curl.rs"]
mod curl;
#[path = "../curl_export.rs"]
mod curl_export;
#[path = "../detect.rs"]
mod detect;
#[path = "../detect_m4c.rs"]
mod detect_m4c;
#[path = "../export_hardening.rs"]
mod export_hardening;
#[path = "../export_masking_r2.rs"]
mod export_masking_r2;
#[path = "../format.rs"]
mod format;
#[path = "../har.rs"]
mod har;
#[path = "../har_export.rs"]
mod har_export;
#[path = "../import_limits.rs"]
mod import_limits;
#[path = "../insomnia.rs"]
mod insomnia;
#[path = "../openapi.rs"]
mod openapi;
#[path = "../openapi_export.rs"]
mod openapi_export;
#[path = "../postman.rs"]
mod postman;
#[path = "../postman_export.rs"]
mod postman_export;
#[path = "../postman_export_ship.rs"]
mod postman_export_ship;
#[path = "../postman_scripts.rs"]
mod postman_scripts;
#[path = "../ship_m4.rs"]
mod ship_m4;
#[path = "../snippet_extra_a.rs"]
mod snippet_extra_a;
#[path = "../snippet_extra_b.rs"]
mod snippet_extra_b;
#[path = "../snippet_main.rs"]
mod snippet_main;
#[path = "../snippet_security.rs"]
mod snippet_security;
#[path = "../swagger2.rs"]
mod swagger2;
