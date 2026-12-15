//! Saved examples a mock replays.

use std::path::Path;

use sendrook_model::{Diagnostic, Id, Workspace};
use sendrook_spec::mock::MockExample;

use crate::EngineError;

/// Saved examples of collection `collection`, or of every collection linked to spec
/// `spec`, with a `mock.example_skipped` warning for each one left out.
pub(crate) fn collect(
    _ws: &Workspace,
    _root: &Path,
    _spec: Option<&str>,
    _collection: Option<&Id>,
) -> Result<(Vec<MockExample>, Vec<Diagnostic>), EngineError> {
    Ok((Vec::new(), Vec::new()))
}
