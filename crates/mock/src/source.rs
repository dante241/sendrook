//! Builds the routing table of a mock from its spec or collection.

use std::path::Path;

use sendrook_model::{Diagnostic, MockDef, MockSource, Workspace};
use sendrook_spec::mock::MockTable;

use sendrook_engine::EngineError;

use super::examples;

/// The table of `def` over workspace `ws` at `root`, with the warnings of its examples.
/// Reads files: run it on the blocking pool.
pub(crate) fn build(
    ws: &Workspace,
    root: &Path,
    def: &MockDef,
) -> Result<(MockTable, Vec<Diagnostic>), EngineError> {
    match &def.source {
        MockSource::Spec { path } => {
            let (text, _) = sendrook_workspace::read_spec(root, path)?;
            let (doc, _) = sendrook_spec::parse::parse(&text)?;
            let (found, warnings) =
                examples::collect(ws, root, Some(path), def.collection.as_ref())?;
            Ok((MockTable::build(Some(&doc), found), warnings))
        }
        MockSource::Collection { id } => {
            let (found, warnings) = examples::collect(ws, root, None, Some(id))?;
            Ok((MockTable::build(None, found), warnings))
        }
    }
}
