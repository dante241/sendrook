//! Module checks: features, host imports and the exports each kind needs.

use sendrook_model::PluginManifest;

use crate::PluginError;

/// Validates `wasm` against the plugin features and the ABI v1 import/export table.
pub fn validate_module(wasm: &[u8], manifest: &PluginManifest) -> Result<(), PluginError> {
    todo!("validate_module({} bytes, {})", wasm.len(), manifest.id)
}

#[cfg(test)]
mod tests;
