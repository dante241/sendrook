//! Collection runner, its plan and preflight, run data files and reporters, through the
//! public engine API.
//! Fixtures live in `support/` (one module per topic).
//!
//! Run: `cargo test -p sendrook-engine --test runner` (one topic: append `<module>::`).

#[cfg(feature = "fixture")]
mod m8b_skip;
#[cfg(feature = "fixture")]
mod mqtt_connect;
#[cfg(feature = "fixture")]
mod mqtt_converge;
#[cfg(feature = "fixture")]
mod mqtt_history;
#[cfg(feature = "fixture")]
mod mqtt_lifecycle;
#[cfg(feature = "fixture")]
mod mqtt_pubsub;
#[cfg(feature = "fixture")]
mod soap_export;
#[cfg(feature = "fixture")]
mod soap_send;
#[cfg(feature = "fixture")]
mod soap_wsdl;
mod support;
#[cfg(feature = "fixture")]
mod ai_artifacts;
#[cfg(feature = "fixture")]
mod ai_context;
#[cfg(feature = "fixture")]
mod ai_keys;
#[cfg(feature = "fixture")]
mod ai_models;
#[cfg(feature = "fixture")]
mod ai_send;
#[cfg(feature = "fixture")]
mod ai_support;
mod chart_axis;
mod data_scope;
#[cfg(feature = "fixture")]
mod dialect_converge;
#[cfg(feature = "fixture")]
mod dialect_history;
#[cfg(feature = "fixture")]
mod dialect_seam;
#[cfg(feature = "fixture")]
mod dialect_skip;
mod errors;
mod events;
mod export_kinds;
mod flow;
#[cfg(feature = "fixture")]
mod git_conflict;
#[cfg(feature = "fixture")]
mod git_init;
#[cfg(feature = "fixture")]
mod git_ops;
#[cfg(feature = "fixture")]
mod git_status;
#[cfg(feature = "fixture")]
mod git_support;
#[cfg(feature = "fixture")]
mod git_sync;
mod gql_operation;
#[cfg(feature = "fixture")]
mod gql_subscription;
mod graphql_schema;
mod graphql_send;
mod grpc_call;
mod grpc_history;
mod grpc_services;
mod grpc_stream;
mod iterations;
mod kind_skip;
mod load_codes;
mod load_drive;
mod load_metrics;
mod load_parse;
mod load_plan;
mod load_report;
mod load_scope;
mod load_spec;
mod mcp_calls;
mod mcp_connect;
mod mcp_history;
mod mcp_security;
mod mcp_stdio;
#[cfg(feature = "fixture")]
mod mock_examples;
#[cfg(feature = "fixture")]
mod mock_live;
#[cfg(feature = "fixture")]
mod mock_reload;
#[cfg(feature = "fixture")]
mod mock_saved;
#[cfg(feature = "fixture")]
mod mock_serve;
mod monitor_codes;
mod monitor_run;
mod plan;
#[cfg(feature = "fixture")]
mod plugins_call;
#[cfg(feature = "fixture")]
mod plugins_export;
#[cfg(feature = "fixture")]
mod plugins_functions;
#[cfg(feature = "fixture")]
mod plugins_host;
#[cfg(feature = "fixture")]
mod plugins_import;
#[cfg(feature = "fixture")]
mod plugins_lifecycle;
#[cfg(feature = "fixture")]
mod plugins_missing;
#[cfg(feature = "fixture")]
mod plugins_store;
#[cfg(feature = "fixture")]
mod plugins_support;
mod preflight;
mod report_html;
mod report_json;
mod report_junit;
mod report_send;
mod report_write;
mod rpc_skip;
mod run_data;
mod run_history;
mod safety;
mod saved;
mod schedule;
mod session_history;
mod session_sse;
mod session_ws;
#[cfg(feature = "fixture")]
mod sio_events;
#[cfg(feature = "fixture")]
mod sio_session;
#[cfg(feature = "fixture")]
mod spec_store;
#[cfg(feature = "fixture")]
mod spec_sync;
mod targets;
mod templates_api;
mod templates_support;
mod templates_watch;
mod themes_store;
