//! Data files of a collection run (CSV or JSON rows of variables).

use std::path::Path;

use sendrook_model::RunData;

use crate::EngineError;

/// Reads the rows of the data file `path`, chosen by its extension (`.csv` or `.json`).
pub fn load_run_data(_path: &Path) -> Result<RunData, EngineError> {
    Err(EngineError::Internal("not implemented".into()))
}
