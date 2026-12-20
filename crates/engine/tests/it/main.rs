//! Engine integration tests through the public API, one binary: each former
//! `tests/<file>.rs` binary is the module `<file>` (`cargo test -p sendrook-engine
//! --test it <file>::`). Tests sharing process-wide state live in the `serial` binary.

// Helpers shared by several modules, built once: `team` holds the m3b and m3
// fixtures (`team::m3b`, `team::m3b::m3`); modules alias them as `common`.
#[path = "../history_scripts_support/mod.rs"]
mod history_scripts_support;
#[path = "../import_batch_support/mod.rs"]
mod import_batch_support;
#[path = "../acceptance_m4b/common.rs"]
mod m4b_common;
#[path = "../scripts_support/mod.rs"]
mod scripts_support;
#[path = "../scripts_vars_support/mod.rs"]
mod scripts_vars_support;
#[path = "../acceptance_m5a/support.rs"]
mod team;
#[path = "../trust_support/mod.rs"]
mod trust_support;

#[path = "../acceptance_extra.rs"]
mod acceptance_extra;
#[path = "../app_identifier.rs"]
mod app_identifier;
#[path = "../app_prefs.rs"]
mod app_prefs;
#[path = "../assertions/main.rs"]
mod assertions;
#[path = "../async_open.rs"]
mod async_open;
#[path = "../auth.rs"]
mod auth;
#[path = "../body_diff_headers.rs"]
mod body_diff_headers;
#[path = "../chain.rs"]
mod chain;
#[path = "../codes_m4c.rs"]
mod codes_m4c;
#[path = "../console.rs"]
mod console;
#[path = "../console_scripts.rs"]
mod console_scripts;
#[path = "../cookies.rs"]
mod cookies;
#[path = "../data_dir.rs"]
mod data_dir;
#[path = "../docs.rs"]
mod docs;
#[path = "../env_config.rs"]
mod env_config;
#[path = "../env_extras.rs"]
mod env_extras;
#[path = "../examples.rs"]
mod examples;
#[path = "../execute.rs"]
mod execute;
#[path = "../export.rs"]
mod export;
#[path = "../export_auth.rs"]
mod export_auth;
#[path = "../export_collection.rs"]
mod export_collection;
#[path = "../export_collection_m4c.rs"]
mod export_collection_m4c;
#[path = "../export_collection_ship.rs"]
mod export_collection_ship;
#[path = "../headers.rs"]
mod headers;
#[path = "../history_api.rs"]
mod history_api;
#[path = "../history_limits.rs"]
mod history_limits;
#[path = "../history_scripts.rs"]
mod history_scripts;
#[path = "../i18n_codes.rs"]
mod i18n_codes;
#[path = "../import.rs"]
mod import;
#[path = "../import_batch.rs"]
mod import_batch;
#[path = "../import_batch_commit.rs"]
mod import_batch_commit;
#[path = "../import_batch_walk.rs"]
mod import_batch_walk;
#[path = "../import_walk_hardening.rs"]
mod import_walk_hardening;
#[path = "../item_scripts.rs"]
mod item_scripts;
#[path = "../leaks.rs"]
mod leaks;
#[path = "../network.rs"]
mod network;
#[path = "../oauth2.rs"]
mod oauth2;
#[path = "../ops.rs"]
mod ops;
#[path = "../path_outside.rs"]
mod path_outside;
#[path = "../response_history_id.rs"]
mod response_history_id;
#[path = "../scripts_chain.rs"]
mod scripts_chain;
#[path = "../scripts_errors.rs"]
mod scripts_errors;
#[path = "../scripts_pipeline.rs"]
mod scripts_pipeline;
#[path = "../scripts_pipeline_edges.rs"]
mod scripts_pipeline_edges;
#[path = "../scripts_same_send.rs"]
mod scripts_same_send;
#[path = "../scripts_secrets.rs"]
mod scripts_secrets;
#[path = "../scripts_send_request.rs"]
mod scripts_send_request;
#[path = "../scripts_vars.rs"]
mod scripts_vars;
#[path = "../secrets.rs"]
mod secrets;
#[path = "../secrets_send.rs"]
mod secrets_send;
#[path = "../send_m1.rs"]
mod send_m1;
#[path = "../sessions.rs"]
mod sessions;
#[path = "../settings.rs"]
mod settings;
#[path = "../settings_revision.rs"]
mod settings_revision;
#[path = "../ship_m4.rs"]
mod ship_m4;
#[path = "../trash.rs"]
mod trash;
#[path = "../trash_history.rs"]
mod trash_history;
#[path = "../trust.rs"]
mod trust;
#[path = "../vars_send.rs"]
mod vars_send;
#[path = "../watch.rs"]
mod watch;
#[path = "../window_local.rs"]
mod window_local;
#[path = "../workspaces.rs"]
mod workspaces;
