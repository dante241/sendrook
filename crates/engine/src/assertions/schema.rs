//! JSON Schema and OpenAPI files of assertions, compiled once per file.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Compiled schemas by absolute file path.
#[derive(Default)]
pub(crate) struct SchemaCache {
    #[expect(dead_code, reason = "filled once schema rows are evaluated")]
    compiled: Mutex<HashMap<PathBuf, (boon::Schemas, boon::SchemaIndex)>>,
}
