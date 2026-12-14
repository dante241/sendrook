//! Three-way sync of a collection with a spec, by field group.

use sendrook_import::ImportedExample;
use sendrook_import::openapi::Generated;
use sendrook_model::{
    Collection, Diagnostic, Id, SyncAdd, SyncConflict, SyncMove, SyncOrphan, SyncUpdate,
};
use serde_json::Value;

use crate::SpecError;

/// The spec being synced: workspace `path` and `hash` (`{:016x}` of `fnv1a64` of its bytes).
pub struct SpecSource<'a> {
    pub path: &'a str,
    pub hash: String,
}

/// A computed sync plan, kept until it is applied.
#[derive(Debug, Clone)]
pub struct Planned {
    pub spec_path: String,
    pub spec_hash: String,
    pub added: Vec<SyncAdd>,
    pub updated: Vec<SyncUpdate>,
    pub conflicts: Vec<SyncConflict>,
    pub moved: Vec<SyncMove>,
    pub orphaned: Vec<SyncOrphan>,
    pub unchanged: u32,
    pub relink: bool,
    pub warnings: Vec<Diagnostic>,
    pub generated: Generated,
}

/// The collection after a sync and the requests it creates, updates and deletes.
#[derive(Debug, Clone)]
pub struct Applied {
    pub collection: Collection,
    pub created: Vec<Id>,
    pub updated: Vec<Id>,
    pub delete: Vec<Id>,
    pub examples: Vec<ImportedExample>,
}

/// The sync plan of `root` into `collection` (`None` = a new collection).
pub fn plan(
    _root: &Value,
    _spec: &SpecSource<'_>,
    _collection: Option<&Collection>,
) -> Result<Planned, SpecError> {
    Err(SpecError::NotOpenapi)
}

/// `planned` applied with the selected `include` keys and `theirs` conflict keys.
pub fn apply(
    _collection: Option<&Collection>,
    _planned: &Planned,
    _include: &[String],
    _theirs: &[String],
) -> Result<Applied, SpecError> {
    Err(SpecError::NotOpenapi)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;
