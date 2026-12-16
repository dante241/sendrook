//! Traits the engine calls out through; the modules built on the engine implement
//! them and the composition root hands them in.

/// Told about the files this engine wrote itself, so a file watcher downstream can
/// skip its own writes. Never blocks.
pub trait OwnWrites: Send + Sync {
    /// The engine wrote the spec file at workspace path `path`.
    fn spec_saved(&self, path: &str);
    /// The engine wrote collections, requests or examples of the workspace.
    fn workspace_written(&self);
}
