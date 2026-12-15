//! Module checks: features, host imports and the exports each kind needs.

use sendrook_model::PluginManifest;
use wasmparser::types::{EntityType, TypesRef};
use wasmparser::{CompositeInnerType, ValType};

use crate::{Export, PluginError, wasm_features};

const I32: ValType = ValType::I32;
const I64: ValType = ValType::I64;

/// A function type as `(params, results)`.
type Signature = (&'static [ValType], &'static [ValType]);

/// The `(i32 i32) -> i64` call of every plugin export and data host import.
const CALL: Signature = (&[I32, I32], &[I64]);
/// `sendrook.log`: `(i32 i32) -> ()`.
const LOG: Signature = (&[I32, I32], &[]);
/// `sr_alloc`: `(i32) -> i32`.
const ALLOC: Signature = (&[I32], &[I32]);

/// Validates `wasm` against the plugin features and the ABI v1 import/export table.
pub fn validate_module(wasm: &[u8], manifest: &PluginManifest) -> Result<(), PluginError> {
    let types = wasmparser::Validator::new_with_features(wasm_features())
        .validate_all(wasm)
        .map_err(|e| PluginError::InvalidModule {
            reason: e.to_string(),
        })?;
    let types = types.as_ref();

    for (module, name, entity) in types.core_imports().into_iter().flatten() {
        let signature = match (module, name) {
            ("sendrook", "log") => Some(LOG),
            ("sendrook", "var_get" | "var_set" | "http") => Some(CALL),
            _ => None,
        };
        if !signature.is_some_and(|signature| is_func(types, entity, signature)) {
            return Err(PluginError::ImportUnknown {
                import: format!("{module}.{name}"),
            });
        }
    }

    let provides = &manifest.provides;
    // `None` stands for the exported memory.
    let mut needed: Vec<(&str, Option<Signature>)> = Vec::new();
    if !provides.auth.is_empty() {
        needed.push((Export::Auth.name(), Some(CALL)));
    }
    if !provides.functions.is_empty() {
        needed.push((Export::Function.name(), Some(CALL)));
    }
    if !provides.importers.is_empty() {
        needed.push((Export::ImportDetect.name(), Some(CALL)));
        needed.push((Export::ImportParse.name(), Some(CALL)));
    }
    if needed.is_empty() {
        return Ok(());
    }
    let required = [("memory", None), ("sr_alloc", Some(ALLOC))]
        .into_iter()
        .chain(needed);
    for (export, signature) in required {
        let found = types
            .core_exports()
            .into_iter()
            .flatten()
            .find(|(name, _)| *name == export)
            .is_some_and(|(_, entity)| match signature {
                None => matches!(entity, EntityType::Memory(_)),
                Some(signature) => is_func(types, entity, signature),
            });
        if !found {
            return Err(PluginError::ExportMissing {
                export: export.to_owned(),
            });
        }
    }
    Ok(())
}

/// Whether `entity` is a function of exactly `(params, results)`.
fn is_func(types: TypesRef<'_>, entity: EntityType, (params, results): Signature) -> bool {
    let EntityType::Func(id) = entity else {
        return false;
    };
    match &types[id].composite_type.inner {
        CompositeInnerType::Func(func) => func.params() == params && func.results() == results,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
