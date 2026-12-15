//! The `openapi` key of `extra`: links of collections, folders and requests to a spec.

use std::collections::BTreeMap;

use sendrook_model::{Collection, Extra, Folder, Request, SyncGroup};
use serde_json::{Map, Value, json};

const KEY: &str = "openapi";

/// `extra.openapi` of a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionLink {
    pub spec: String,
    pub spec_hash: String,
    pub sync: BTreeMap<SyncGroup, String>,
}

/// `extra.openapi` of a request; `operation_id` is the `operationId` of the operation, when
/// it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestLink {
    pub operation: String,
    pub operation_id: Option<String>,
    pub sync: BTreeMap<SyncGroup, String>,
}

pub fn collection_link(collection: &Collection) -> Option<CollectionLink> {
    let link = collection.extra.get(KEY)?;
    Some(CollectionLink {
        spec: link.get("spec")?.as_str()?.to_owned(),
        spec_hash: str_at(link, "spec_hash"),
        sync: read_sync(link),
    })
}

pub fn request_link(request: &Request) -> Option<RequestLink> {
    let link = request.extra.get(KEY)?;
    Some(RequestLink {
        operation: link.get("operation")?.as_str()?.to_owned(),
        operation_id: link
            .get("operation_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        sync: read_sync(link),
    })
}

pub fn folder_tag(folder: &Folder) -> Option<String> {
    Some(folder.extra.get(KEY)?.get("tag")?.as_str()?.to_owned())
}

pub fn set_collection_link(collection: &mut Collection, link: &CollectionLink) {
    collection.extra.insert(
        KEY.into(),
        json!({"spec": link.spec, "spec_hash": link.spec_hash, "sync": write_sync(&link.sync)}),
    );
}

pub fn set_request_link(request: &mut Request, link: &RequestLink) {
    let mut value = json!({"operation": link.operation, "sync": write_sync(&link.sync)});
    if let Some(id) = &link.operation_id {
        value["operation_id"] = json!(id);
    }
    request.extra.insert(KEY.into(), value);
}

pub fn set_folder_tag(folder: &mut Folder, tag: &str) {
    folder.extra.insert(KEY.into(), json!({ "tag": tag }));
}

/// `extra` without its `openapi` link.
pub fn strip(extra: &mut Extra) {
    extra.remove(KEY);
}

fn str_at(link: &Value, key: &str) -> String {
    link.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Hashes keyed by the snake_case group name; unknown groups and non-string hashes are skipped.
fn read_sync(link: &Value) -> BTreeMap<SyncGroup, String> {
    let Some(Value::Object(sync)) = link.get("sync") else {
        return BTreeMap::new();
    };
    sync.iter()
        .filter_map(|(group, hash)| {
            let group = serde_json::from_value(Value::String(group.clone())).ok()?;
            Some((group, hash.as_str()?.to_owned()))
        })
        .collect()
}

fn write_sync(sync: &BTreeMap<SyncGroup, String>) -> Map<String, Value> {
    sync.iter()
        .map(|(group, hash)| (group_name(*group).to_owned(), Value::String(hash.clone())))
        .collect()
}

/// The snake_case name of `group`, as in plan keys and `extra.openapi.sync`.
pub(crate) fn group_name(group: SyncGroup) -> &'static str {
    match group {
        SyncGroup::Name => "name",
        SyncGroup::Url => "url",
        SyncGroup::Params => "params",
        SyncGroup::Headers => "headers",
        SyncGroup::Body => "body",
        SyncGroup::Auth => "auth",
        SyncGroup::Description => "description",
        SyncGroup::BaseUrl => "base_url",
    }
}

#[cfg(test)]
mod tests;
