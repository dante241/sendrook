//! Collection runner, run data files and reporters, through the public engine API.
//! Fixtures live in `support/` (one module per topic).
//!
//! Run: `cargo test -p sendrook-engine --test runner` (one topic: append `<module>::`).

mod support;

mod data_scope;
mod errors;
mod events;
mod flow;
mod iterations;
mod report_json;
mod report_junit;
mod report_send;
mod run_data;
mod safety;
mod targets;
