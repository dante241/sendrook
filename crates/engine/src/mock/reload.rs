//! Reloads running mocks when their spec or collection changes.

use crate::Engine;

/// The reload task of an engine.
#[derive(Default)]
pub(crate) struct Reload {}

/// Starts the reload task of `engine` unless it runs.
#[expect(dead_code, reason = "called once mocks start")]
pub(crate) fn ensure(_engine: &Engine) {}

impl Engine {
    /// Signals that the engine wrote spec `path`.
    #[expect(dead_code, reason = "called once spec saves reload mocks")]
    pub(crate) fn mock_spec_saved(&self, _path: &str) {}

    /// Signals that the engine wrote the workspace.
    #[expect(dead_code, reason = "called once workspace writes reload mocks")]
    pub(crate) fn mock_workspace_written(&self) {}
}
