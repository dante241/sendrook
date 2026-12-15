//! Plugin manifest: `plugin.json` or the `sendrook-plugin` custom section.

use sendrook_model::PluginManifest;

use crate::PluginError;

/// Parses and checks a manifest; the first failed check wins.
pub fn parse_manifest(bytes: &[u8], file: &str) -> Result<PluginManifest, PluginError> {
    todo!("parse_manifest({} bytes, {file})", bytes.len())
}

/// The first `sendrook-plugin` custom section of `wasm`, if any.
pub fn embedded_manifest(wasm: &[u8]) -> Result<Option<Vec<u8>>, PluginError> {
    todo!("embedded_manifest({} bytes)", wasm.len())
}

#[cfg(test)]
mod tests;
