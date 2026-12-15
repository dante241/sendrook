//! The wasmtime sandbox that runs plugin exports.

use crate::{Export, Limits, PluginError};

/// What a running plugin may ask of the host; each answer is a JSON document.
/// Time spent in `var_get`, `var_set` and `http` does not count toward the timeout.
pub trait Host {
    fn log(&mut self, line: &str);
    fn var_get(&mut self, input: &[u8]) -> Vec<u8>;
    fn var_set(&mut self, input: &[u8]) -> Vec<u8>;
    fn http(&mut self, input: &[u8]) -> Vec<u8>;
}

/// One wasmtime engine with its compiled modules.
pub struct Runtime {
    _engine: wasmtime::Engine,
}

impl Runtime {
    pub fn new() -> Result<Runtime, PluginError> {
        todo!("Runtime::new")
    }

    /// Runs `export` of the module `wasm` (cached by `sha256`) with `input`.
    #[expect(clippy::too_many_arguments)]
    pub fn call(
        &self,
        sha256: &str,
        wasm: &[u8],
        export: Export,
        input: &[u8],
        host: &mut dyn Host,
        limits: &Limits,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Vec<u8>, PluginError> {
        let _ = (sha256, wasm, export, input, host, limits, cancelled);
        todo!("Runtime::call")
    }
}

#[cfg(test)]
mod tests;
