//! Three-way sync of a collection with a spec, by field group.

use std::collections::{BTreeMap, HashMap, HashSet};

use sendrook_import::openapi::{Generated, generate, operation_key};
use sendrook_import::{ImportError, ImportedExample};
use sendrook_model::{
    Collection, Diagnostic, Id, Item, Request, SyncAdd, SyncConflict, SyncGroup, SyncMove,
    SyncOrphan, SyncUpdate,
};
use serde_json::{Value, json};

use crate::SpecError;
use crate::hash::group_hash;
use crate::link::{
    CollectionLink, RequestLink, collection_link, group_name, request_link, set_collection_link,
    set_folder_tag, set_request_link,
};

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

const REQUEST_GROUPS: [SyncGroup; 7] = [
    SyncGroup::Name,
    SyncGroup::Url,
    SyncGroup::Params,
    SyncGroup::Headers,
    SyncGroup::Body,
    SyncGroup::Auth,
    SyncGroup::Description,
];
const COLLECTION_GROUPS: [SyncGroup; 3] =
    [SyncGroup::Name, SyncGroup::Description, SyncGroup::BaseUrl];
const PREVIEW_CHARS: usize = 200;

/// The sync plan of `root` into `collection` (`None` = a new collection).
pub fn plan(
    root: &Value,
    spec: &SpecSource<'_>,
    collection: Option<&Collection>,
) -> Result<Planned, SpecError> {
    let generated = generate(root).map_err(spec_error)?;
    let mut planned = Planned {
        spec_path: spec.path.to_owned(),
        spec_hash: spec.hash.clone(),
        added: vec![],
        updated: vec![],
        conflicts: vec![],
        moved: vec![],
        orphaned: vec![],
        unchanged: 0,
        relink: false,
        warnings: generated.imported.warnings.clone(),
        generated,
    };
    let theirs = spec_collection(&planned.generated);
    let Some(ours) = collection else {
        let folders = folder_of_request(theirs);
        let by_id = requests_by_id(theirs);
        planned.added = planned
            .generated
            .origins
            .iter()
            .map(|(id, operation)| SyncAdd {
                key: format!("add:{operation}"),
                operation: operation.clone(),
                name: by_id.get(id).map(|r| r.name.clone()).unwrap_or_default(),
                folder: folders.get(id).cloned(),
            })
            .collect();
        return Ok(planned);
    };

    let spec_ops = spec_operations(&planned.generated);
    let matching = match_requests(ours, &spec_ops);
    planned.warnings.extend(matching.warnings);
    let link = collection_link(ours);
    planned.relink = link
        .as_ref()
        .is_none_or(|l| l.spec != spec.path || l.spec_hash != spec.hash);
    for request in tree(&ours.items) {
        let Some(operation) = matching.operations.get(&request.id) else {
            continue;
        };
        let spec_request = spec_ops[operation.as_str()];
        let before = planned.conflicts.len();
        if request_link(request).is_none() {
            planned.relink = true;
            planned.conflicts.extend(unlinked_conflicts(
                &REQUEST_GROUPS,
                |g| request_group(request, g),
                |g| request_group(spec_request, g),
                &request.id.to_string(),
                Some(request.id),
                &request.name,
            ));
        }
        if planned.conflicts.len() == before {
            planned.unchanged += 1;
        }
    }
    if link.is_none() {
        planned.conflicts.extend(unlinked_conflicts(
            &COLLECTION_GROUPS,
            |g| collection_group(ours, g),
            |g| collection_group(theirs, g),
            "collection",
            None,
            &ours.name,
        ));
    }
    Ok(planned)
}

/// `planned` applied with the selected `include` keys and `theirs` conflict keys.
pub fn apply(
    collection: Option<&Collection>,
    planned: &Planned,
    include: &[String],
    theirs: &[String],
) -> Result<Applied, SpecError> {
    let known: HashSet<&str> = planned
        .added
        .iter()
        .map(|a| a.key.as_str())
        .chain(planned.updated.iter().map(|u| u.key.as_str()))
        .chain(planned.conflicts.iter().map(|c| c.key.as_str()))
        .chain(planned.moved.iter().map(|m| m.key.as_str()))
        .chain(planned.orphaned.iter().map(|o| o.key.as_str()))
        .collect();
    if let Some(key) = include
        .iter()
        .chain(theirs)
        .find(|k| !known.contains(k.as_str()))
    {
        return Err(SpecError::UnknownItem { key: key.clone() });
    }
    if include.is_empty() && theirs.is_empty() && !planned.relink {
        return Err(SpecError::NothingSelected);
    }
    Ok(match collection {
        None => new_collection(planned, include),
        Some(ours) => relink(ours, planned),
    })
}

/// The generated collection with the requests of the included `add:` keys, linked to the spec.
fn new_collection(planned: &Planned, include: &[String]) -> Applied {
    let generated = &planned.generated;
    let included: HashSet<&str> = include.iter().map(String::as_str).collect();
    let keep: HashSet<Id> = generated
        .origins
        .iter()
        .filter(|(_, operation)| included.contains(format!("add:{operation}").as_str()))
        .map(|(id, _)| *id)
        .collect();
    let operations: HashMap<Id, &str> = generated
        .origins
        .iter()
        .map(|(id, operation)| (*id, operation.as_str()))
        .collect();
    let tags: HashMap<Id, &str> = generated
        .tags
        .iter()
        .map(|(id, tag)| (*id, tag.as_str()))
        .collect();

    let mut collection = spec_collection(generated).clone();
    retain_requests(&mut collection.items, &keep);
    for item in &mut collection.items {
        if let Item::Folder(folder) = item
            && let Some(tag) = tags.get(&folder.id)
        {
            set_folder_tag(folder, tag);
        }
    }
    for_each_request(&mut collection.items, &mut |request| {
        let link = RequestLink {
            operation: operations[&request.id].to_owned(),
            sync: request_hashes(request),
        };
        set_request_link(request, &link);
    });
    link_collection(&mut collection, planned, spec_collection(generated));

    let created = tree(&collection.items).iter().map(|r| r.id).collect();
    let examples = generated
        .imported
        .examples
        .iter()
        .filter(|e| keep.contains(&e.example.request_id))
        .cloned()
        .collect();
    Applied {
        collection,
        created,
        updated: vec![],
        delete: vec![],
        examples,
    }
}

/// `ours` with the link and base hashes of the spec on the collection and every matched request.
fn relink(ours: &Collection, planned: &Planned) -> Applied {
    let spec_ops = spec_operations(&planned.generated);
    let matching = match_requests(ours, &spec_ops);
    let mut collection = ours.clone();
    for_each_request(&mut collection.items, &mut |request| {
        if let Some(operation) = matching.operations.get(&request.id) {
            let link = RequestLink {
                operation: operation.clone(),
                sync: request_hashes(spec_ops[operation.as_str()]),
            };
            set_request_link(request, &link);
        }
    });
    link_collection(
        &mut collection,
        planned,
        spec_collection(&planned.generated),
    );
    Applied {
        collection,
        created: vec![],
        updated: vec![],
        delete: vec![],
        examples: vec![],
    }
}

fn link_collection(collection: &mut Collection, planned: &Planned, spec: &Collection) {
    let link = CollectionLink {
        spec: planned.spec_path.clone(),
        spec_hash: planned.spec_hash.clone(),
        sync: COLLECTION_GROUPS
            .iter()
            .map(|g| (*g, group_hash(&collection_group(spec, *g))))
            .collect(),
    };
    set_collection_link(collection, &link);
}

/// Requests of `ours` matched to a spec operation, and the warnings of the matching.
struct Matching {
    operations: HashMap<Id, String>,
    warnings: Vec<Diagnostic>,
}

/// Matches by `extra.openapi.operation` first, then unlinked requests by method + URL with
/// `{{baseUrl}}` dropped and `:name` read as `{name}`; each operation matches once.
fn match_requests(ours: &Collection, spec_ops: &HashMap<String, &Request>) -> Matching {
    let requests = tree(&ours.items);
    let mut matching = Matching {
        operations: HashMap::new(),
        warnings: vec![],
    };
    let mut claimed: HashSet<String> = HashSet::new();
    for request in &requests {
        let Some(link) = request_link(request) else {
            continue;
        };
        if !spec_ops.contains_key(&link.operation) {
            continue;
        }
        if claimed.insert(link.operation.clone()) {
            matching.operations.insert(request.id, link.operation);
        } else {
            let mut warning = Diagnostic::new(
                "spec.sync_duplicate_link",
                format!(
                    "{} is linked from more than one request; only the first is synced",
                    link.operation
                ),
            );
            warning.args.insert("operation".into(), link.operation);
            matching.warnings.push(warning);
        }
    }
    for request in requests {
        if request_link(request).is_some() {
            continue;
        }
        let operation = url_operation(request);
        if spec_ops.contains_key(&operation) && claimed.insert(operation.clone()) {
            matching.operations.insert(request.id, operation);
        }
    }
    matching
}

/// The operation key of a request URL: `{{baseUrl}}/pets/:id?x=1` → `GET /pets/{id}`.
fn url_operation(request: &Request) -> String {
    let url = request
        .url
        .strip_prefix("{{baseUrl}}")
        .unwrap_or(&request.url);
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path: Vec<String> = path
        .split('/')
        .map(|segment| match segment.strip_prefix(':') {
            Some(name) => format!("{{{name}}}"),
            None => segment.to_owned(),
        })
        .collect();
    operation_key(&request.method, &path.join("/"))
}

/// Groups that differ between a request or collection never linked and the spec: with no
/// base to tell who changed them, each is a conflict.
fn unlinked_conflicts(
    groups: &[SyncGroup],
    ours: impl Fn(SyncGroup) -> Value,
    theirs: impl Fn(SyncGroup) -> Value,
    key: &str,
    request: Option<Id>,
    name: &str,
) -> Vec<SyncConflict> {
    groups
        .iter()
        .filter_map(|&group| {
            let (ours, theirs) = (ours(group), theirs(group));
            (ours != theirs).then(|| SyncConflict {
                key: format!("con:{key}:{}", group_name(group)),
                request,
                name: name.to_owned(),
                group,
                ours: preview(&ours),
                theirs: preview(&theirs),
            })
        })
        .collect()
}

fn preview(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    text.chars().take(PREVIEW_CHARS).collect()
}

/// The canonical JSON of a request group, as hashed into `extra.openapi.sync`.
fn request_group(request: &Request, group: SyncGroup) -> Value {
    let rows = |rows: &[sendrook_model::KeyValue]| -> Value {
        rows.iter()
            .map(|kv| json!([kv.key, kv.value, kv.enabled, kv.description]))
            .collect()
    };
    match group {
        SyncGroup::Name => json!(request.name),
        SyncGroup::Url => {
            let names: Vec<&str> = request.path_params.iter().map(|p| p.key.as_str()).collect();
            json!([request.method, request.url, names])
        }
        SyncGroup::Params => rows(&request.params),
        SyncGroup::Headers => rows(&request.headers),
        SyncGroup::Body => serde_json::to_value(&request.body).expect("body json"),
        SyncGroup::Auth => serde_json::to_value(&request.auth).expect("auth json"),
        SyncGroup::Description => json!(request.description),
        SyncGroup::BaseUrl => Value::Null,
    }
}

/// The canonical JSON of a collection group: `name`, `description`, `base_url`.
fn collection_group(collection: &Collection, group: SyncGroup) -> Value {
    match group {
        SyncGroup::Name => json!(collection.name),
        SyncGroup::Description => json!(collection.description),
        SyncGroup::BaseUrl => json!(
            collection
                .variables
                .iter()
                .find(|v| v.key == "baseUrl")
                .map_or("", |v| v.value.as_str())
        ),
        _ => Value::Null,
    }
}

fn request_hashes(request: &Request) -> BTreeMap<SyncGroup, String> {
    REQUEST_GROUPS
        .iter()
        .map(|g| (*g, group_hash(&request_group(request, *g))))
        .collect()
}

fn spec_collection(generated: &Generated) -> &Collection {
    &generated.imported.collections[0]
}

/// The generated request of each operation key.
fn spec_operations(generated: &Generated) -> HashMap<String, &Request> {
    let by_id = requests_by_id(spec_collection(generated));
    generated
        .origins
        .iter()
        .filter_map(|(id, operation)| Some((operation.clone(), *by_id.get(id)?)))
        .collect()
}

fn requests_by_id(collection: &Collection) -> HashMap<Id, &Request> {
    tree(&collection.items)
        .into_iter()
        .map(|r| (r.id, r))
        .collect()
}

/// The name of the folder holding each request of `collection`.
fn folder_of_request(collection: &Collection) -> HashMap<Id, String> {
    let mut out = HashMap::new();
    for item in &collection.items {
        if let Item::Folder(folder) = item {
            for request in tree(&folder.items) {
                out.insert(request.id, folder.name.clone());
            }
        }
    }
    out
}

/// Requests of `items` in tree order.
fn tree(items: &[Item]) -> Vec<&Request> {
    let mut out = vec![];
    for item in items {
        match item {
            Item::Request(request) => out.push(request),
            Item::Folder(folder) => out.extend(tree(&folder.items)),
        }
    }
    out
}

fn for_each_request(items: &mut [Item], f: &mut impl FnMut(&mut Request)) {
    for item in items {
        match item {
            Item::Request(request) => f(request),
            Item::Folder(folder) => for_each_request(&mut folder.items, f),
        }
    }
}

/// `items` with only the requests in `keep`; folders left empty are dropped.
fn retain_requests(items: &mut Vec<Item>, keep: &HashSet<Id>) {
    items.retain_mut(|item| match item {
        Item::Request(request) => keep.contains(&request.id),
        Item::Folder(folder) => {
            retain_requests(&mut folder.items, keep);
            !folder.items.is_empty()
        }
    });
}

fn spec_error(error: ImportError) -> SpecError {
    match error {
        ImportError::UnsupportedVersion { version, .. } => {
            SpecError::VersionUnsupported { version }
        }
        _ => SpecError::NotOpenapi,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;
