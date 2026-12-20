//! Integration tests of `sendrook-http`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-http --test it <file>::`.

#[path = "../common/mod.rs"]
mod common;

#[path = "../acceptance_extra.rs"]
mod acceptance_extra;
#[path = "../auto_headers.rs"]
mod auto_headers;
#[path = "../client_certs.rs"]
mod client_certs;
#[path = "../cookie_jar.rs"]
mod cookie_jar;
#[path = "../header_origin.rs"]
mod header_origin;
#[path = "../proxy.rs"]
mod proxy;
#[path = "../send_body.rs"]
mod send_body;
#[path = "../send_hardening.rs"]
mod send_hardening;
#[path = "../send_options.rs"]
mod send_options;
#[path = "../send_stream.rs"]
mod send_stream;
#[path = "../send_transport.rs"]
mod send_transport;
#[path = "../tls_info.rs"]
mod tls_info;
#[path = "../wire_auth.rs"]
mod wire_auth;
