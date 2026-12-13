//! A load test spec as typed in the GUI, parsed into a `LoadConfig`.

use sendrook_model::{LoadConfig, LoadSpec};

use crate::EngineError;

/// Parses the fields of `spec`; limits are checked by `load_plan`.
pub fn spec_config(_spec: &LoadSpec) -> Result<LoadConfig, EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}
