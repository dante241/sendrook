//! IPC commands, one module per domain; each is a thin wrapper over the engine.

pub(crate) mod app;
pub(crate) mod item;
pub(crate) mod request;
pub(crate) mod response;
pub(crate) mod settings;
pub(crate) mod workspace;
