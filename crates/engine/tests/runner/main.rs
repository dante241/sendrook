//! Collection runner, its plan and preflight, run data files and reporters, through the
//! public engine API.
//! Fixtures live in `support/` (one module per topic).
//!
//! Run: `cargo test -p sendrook-engine --test runner` (one topic: append `<module>::`).

mod support;

mod chart_axis;
mod data_scope;
mod errors;
mod events;
mod flow;
mod iterations;
mod load_codes;
mod load_drive;
mod load_metrics;
mod load_parse;
mod load_plan;
mod load_report;
mod load_scope;
mod load_spec;
mod monitor_codes;
mod monitor_run;
mod plan;
mod preflight;
mod report_html;
mod report_json;
mod report_junit;
mod report_send;
mod report_write;
mod run_data;
mod run_history;
mod safety;
mod saved;
mod schedule;
mod targets;
