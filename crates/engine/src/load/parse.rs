//! Durations and percentages as written on the command line.

use crate::EngineError;

/// `text` (`500ms`, `30s`, `2m`, `1h`) in milliseconds.
pub fn parse_duration(_text: &str) -> Result<u64, EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}

/// `text` (`1`, `1.5`, `2%`) as a percentage.
pub fn parse_error_rate(_text: &str) -> Result<f64, EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}
