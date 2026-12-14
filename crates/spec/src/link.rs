//! The `openapi` key of `extra`: links of collections, folders and requests to a spec.

use std::collections::BTreeMap;

use sendrook_model::{Collection, Extra, Folder, Request, SyncGroup};

/// `extra.openapi` of a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionLink {
    pub spec: String,
    pub spec_hash: String,
    pub sync: BTreeMap<SyncGroup, String>,
}

/// `extra.openapi` of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestLink {
    pub operation: String,
    pub sync: BTreeMap<SyncGroup, String>,
}

pub fn collection_link(_collection: &Collection) -> Option<CollectionLink> {
    None
}

pub fn request_link(_request: &Request) -> Option<RequestLink> {
    None
}

pub fn folder_tag(_folder: &Folder) -> Option<String> {
    None
}

pub fn set_collection_link(_collection: &mut Collection, _link: &CollectionLink) {}

pub fn set_request_link(_request: &mut Request, _link: &RequestLink) {}

pub fn set_folder_tag(_folder: &mut Folder, _tag: &str) {}

/// `extra` without its `openapi` link.
pub fn strip(_extra: &mut Extra) {}

#[cfg(test)]
mod tests;
