//! IPC commands, one module per domain; each is a thin wrapper over the engine.

pub(crate) mod app;
pub(crate) mod auth;
pub(crate) mod collection;
pub(crate) mod console;
pub(crate) mod cookie;
pub(crate) mod env;
pub(crate) mod example;
pub(crate) mod history;
pub(crate) mod import;
pub(crate) mod item;
pub(crate) mod load;
pub(crate) mod menu;
pub(crate) mod monitor;
pub(crate) mod request;
pub(crate) mod response;
pub(crate) mod run;
pub(crate) mod secret;
pub(crate) mod settings;
pub(crate) mod trust;
pub(crate) mod window;
pub(crate) mod workspace;
pub(crate) mod workspaces;

use sendrook_model::ErrorInfo;

/// Error of a command whose implementation is not wired yet.
fn not_wired(command: &str) -> ErrorInfo {
    crate::internal(format!("{command} is not available"))
}
