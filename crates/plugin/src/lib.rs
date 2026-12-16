//! WASM plugins: manifest parsing, module checks, permission globs and the
//! wasmtime sandbox. Synchronous, no disk IO, no tokio; the engine is the only user.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

pub mod grants;
pub mod manifest;
pub mod module;
pub mod runtime;

pub use grants::{glob_valid, host_allowed};
pub use manifest::{embedded_manifest, parse_manifest};
pub use module::validate_module;
pub use runtime::{Host, Runtime};

/// Name of the custom section that holds the manifest of a single-file plugin.
pub const MANIFEST_SECTION: &str = "sendrook-plugin";
/// Largest manifest accepted, in bytes.
pub const MANIFEST_LIMIT: u64 = 262_144;
/// Largest module accepted, in bytes.
pub const MODULE_LIMIT: u64 = 16_777_216;
/// Largest inline theme of a manifest, in bytes once serialised.
pub const THEME_LIMIT: u64 = 65_536;
/// Variable prefixes no plugin may claim (`process` is the template's env namespace).
pub const RESERVED_PREFIXES: &[&str] = &["process"];

/// The WebAssembly features a plugin may use: MVP, bulk memory, multi-value,
/// sign extension and reference types, without the GC types that `WASM1`
/// includes (the runtime is built without GC support). Module validation and
/// the runtime `Config` both read this one set.
pub fn wasm_features() -> wasmparser::WasmFeatures {
    use wasmparser::WasmFeatures as F;
    (F::WASM1 | F::BULK_MEMORY | F::MULTI_VALUE | F::SIGN_EXTENSION | F::REFERENCE_TYPES)
        & !F::GC_TYPES
}

/// Time and memory limits of one plugin call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub timeout_ms: u64,
    pub memory_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout_ms: 5000,
            memory_bytes: 67_108_864,
        }
    }
}

/// A plugin export the host calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Auth,
    Function,
    ImportDetect,
    ImportParse,
}

impl Export {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auth => "sr_auth",
            Self::Function => "sr_function",
            Self::ImportDetect => "sr_import_detect",
            Self::ImportParse => "sr_import_parse",
        }
    }
}

/// Why a plugin could not be read, checked or run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginError {
    #[error("no plugin manifest was found in {file}")]
    ManifestMissing { file: String },
    #[error("the plugin manifest in {file} is not valid ({reason})")]
    ManifestInvalid { file: String, reason: String },
    #[error("plugin interface version {abi} is not supported")]
    AbiUnsupported { abi: u32 },
    #[error("the plugin does not provide {export}")]
    ExportMissing { export: String },
    #[error("the plugin asks for {import}, which plugins cannot use")]
    ImportUnknown { import: String },
    #[error("the plugin file is not a valid WebAssembly module ({reason})")]
    InvalidModule { reason: String },
    #[error("{file} is too large ({bytes} bytes, at most {max})")]
    TooLarge { file: String, bytes: u64, max: u64 },
    #[error("the plugin failed: {message}")]
    Failed { message: String },
    #[error("the plugin returned data that cannot be read ({reason})")]
    Abi { reason: String },
    #[error("the plugin did not finish within {ms} ms")]
    Timeout { ms: u64 },
    #[error("the plugin needed more than {max} bytes of memory")]
    Memory { max: u64 },
    #[error("the plugin call was cancelled")]
    Cancelled,
    #[error("the plugin stopped with an error ({reason})")]
    Trap { reason: String },
}

impl PluginError {
    /// Stable code, as in the engine's `plugin.*` codes.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ManifestMissing { .. } => "plugin.manifest_missing",
            Self::ManifestInvalid { .. } => "plugin.manifest_invalid",
            Self::AbiUnsupported { .. } => "plugin.abi_unsupported",
            Self::ExportMissing { .. } => "plugin.export_missing",
            Self::ImportUnknown { .. } => "plugin.import_unknown",
            Self::InvalidModule { .. } => "plugin.invalid_module",
            Self::TooLarge { .. } => "plugin.too_large",
            Self::Failed { .. } => "plugin.failed",
            Self::Abi { .. } => "plugin.abi",
            Self::Timeout { .. } => "plugin.timeout",
            Self::Memory { .. } => "plugin.memory",
            Self::Cancelled => "plugin.cancelled",
            Self::Trap { .. } => "plugin.trap",
        }
    }

    /// The fields by name; numbers as decimal strings.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::ManifestMissing { file } => vec![("file", file.clone())],
            Self::ManifestInvalid { file, reason } => {
                vec![("file", file.clone()), ("reason", reason.clone())]
            }
            Self::AbiUnsupported { abi } => vec![("abi", abi.to_string())],
            Self::ExportMissing { export } => vec![("export", export.clone())],
            Self::ImportUnknown { import } => vec![("import", import.clone())],
            Self::InvalidModule { reason } | Self::Abi { reason } | Self::Trap { reason } => {
                vec![("reason", reason.clone())]
            }
            Self::TooLarge { file, bytes, max } => vec![
                ("file", file.clone()),
                ("bytes", bytes.to_string()),
                ("max", max.to_string()),
            ],
            Self::Failed { message } => vec![("message", message.clone())],
            Self::Timeout { ms } => vec![("ms", ms.to_string())],
            Self::Memory { max } => vec![("max", max.to_string())],
            Self::Cancelled => vec![],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}

#[cfg(test)]
mod examples_tests;
#[cfg(test)]
mod tests;
