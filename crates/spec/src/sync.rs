//! Three-way sync of a collection with a spec, by field group.

use std::collections::{BTreeMap, HashMap, HashSet};

use sendrook_import::openapi::{Generated, generate, operation_key};
use sendrook_import::{ImportError, ImportedExample};
use sendrook_model::{
    Collection, Diagnostic, Folder, Id, Item, Request, SyncAdd, SyncConflict, SyncGroup, SyncMove,
    SyncOrphan, SyncUpdate,
};
use serde_json::{Value, json};

use crate::SpecError;
use crate::hash::group_hash;
use crate::link::{
    CollectionLink, RequestLink, collection_link, folder_tag, group_name, request_link,
    set_collection_link, set_folder_tag, set_request_link,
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
    /// The `operationId` of each operation key that has one.
    pub operation_ids: HashMap<String, String>,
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
        operation_ids: operation_ids(root),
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
    let mut matching = match_requests(ours, &spec_ops, &ops_by_id(&planned));
    planned.warnings.append(&mut matching.warnings);
    let link = collection_link(ours);
    planned.relink = link
        .as_ref()
        .is_none_or(|l| l.spec != spec.path || l.spec_hash != spec.hash);
    for request in tree(&ours.items) {
        let request_link = request_link(request);
        let Some(operation) = matching.operations.get(&request.id) else {
            if let Some(l) = request_link
                && !spec_ops.contains_key(&l.operation)
            {
                planned.orphaned.push(SyncOrphan {
                    key: format!("del:{}", request.id),
                    request: request.id,
                    name: request.name.clone(),
                    operation: l.operation,
                });
            }
            continue;
        };
        let spec_request = spec_ops[operation.as_str()];
        let moved_from = matching.moved.get(&request.id);
        if let Some(from) = moved_from {
            planned.moved.push(SyncMove {
                key: format!("mov:{}", request.id),
                request: request.id,
                name: request.name.clone(),
                from: from.clone(),
                to: operation.clone(),
            });
        }
        planned.relink |= request_link.is_none();
        let base = request_link.map(|l| l.sync).unwrap_or_default();
        let groups: Vec<SyncGroup> = REQUEST_GROUPS
            .into_iter()
            .filter(|g| moved_from.is_none() || *g != SyncGroup::Url)
            .collect();
        let (updated, conflicts) = three_way(
            &groups,
            &base,
            |g| request_group(request, g),
            |g| request_group(spec_request, g),
            &request.id.to_string(),
            Some(request.id),
            &request.name,
        );
        if updated.is_empty() && conflicts.is_empty() && moved_from.is_none() {
            planned.unchanged += 1;
        }
        if !updated.is_empty() {
            planned.updated.push(SyncUpdate {
                key: format!("upd:{}", request.id),
                request: Some(request.id),
                name: request.name.clone(),
                groups: updated,
            });
        }
        planned.conflicts.extend(conflicts);
    }
    let base = link.map(|l| l.sync).unwrap_or_default();
    let (updated, conflicts) = three_way(
        &COLLECTION_GROUPS,
        &base,
        |g| collection_group(ours, g),
        |g| collection_group(theirs, g),
        "collection",
        None,
        &ours.name,
    );
    if !updated.is_empty() {
        planned.updated.push(SyncUpdate {
            key: "upd:collection".into(),
            request: None,
            name: ours.name.clone(),
            groups: updated,
        });
    }
    planned.conflicts.extend(conflicts);

    let claimed: HashSet<&str> = matching.operations.values().map(String::as_str).collect();
    let tags = request_tags(&planned.generated);
    let by_id = requests_by_id(theirs);
    planned.added = planned
        .generated
        .origins
        .iter()
        .filter(|(_, operation)| !claimed.contains(operation.as_str()))
        .map(|(id, operation)| SyncAdd {
            key: format!("add:{operation}"),
            operation: operation.clone(),
            name: by_id.get(id).map(|r| r.name.clone()).unwrap_or_default(),
            folder: tags.get(id).map(|tag| {
                target_folder(&ours.items, tag).map_or_else(|| tag.clone(), |f| f.name.clone())
            }),
        })
        .collect();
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
        Some(ours) => update(ours, planned, include, theirs),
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
        let operation = operations[&request.id];
        let link = RequestLink {
            operation: operation.to_owned(),
            operation_id: planned.operation_ids.get(operation).cloned(),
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

/// `ours` with the included updates, moves and additions and the `theirs` conflicts applied;
/// the collection and every matched request get the link and the spec hash of every group as
/// their new base (kept conflicts too). A move left out keeps its old operation and URL base.
fn update(ours: &Collection, planned: &Planned, include: &[String], theirs: &[String]) -> Applied {
    let generated = &planned.generated;
    let spec = spec_collection(generated);
    let spec_ops = spec_operations(generated);
    let matching = match_requests(ours, &spec_ops, &ops_by_id(planned));
    let include: HashSet<&str> = include.iter().map(String::as_str).collect();
    let theirs: HashSet<&str> = theirs.iter().map(String::as_str).collect();
    // Groups taken from the spec for `target` (`None` = the collection).
    let picked = |target: Option<Id>| -> Vec<SyncGroup> {
        let updated = planned
            .updated
            .iter()
            .filter(|u| u.request == target && include.contains(u.key.as_str()))
            .flat_map(|u| u.groups.iter().copied());
        let conflicts = planned
            .conflicts
            .iter()
            .filter(|c| c.request == target && theirs.contains(c.key.as_str()))
            .map(|c| c.group);
        updated.chain(conflicts).collect()
    };

    let mut collection = ours.clone();
    let mut updated = vec![];
    for_each_request(&mut collection.items, &mut |request| {
        let Some(operation) = matching.operations.get(&request.id) else {
            return;
        };
        let spec_request = spec_ops[operation.as_str()];
        let mut groups = picked(Some(request.id));
        let moved = matching.moved.contains_key(&request.id);
        let move_now = moved && include.contains(format!("mov:{}", request.id).as_str());
        if move_now {
            groups.push(SyncGroup::Url);
        }
        for group in &groups {
            copy_group(request, spec_request, *group);
        }
        if !groups.is_empty() {
            updated.push(request.id);
        }
        let mut link = RequestLink {
            operation: operation.clone(),
            operation_id: planned.operation_ids.get(operation).cloned(),
            sync: request_hashes(spec_request),
        };
        if moved
            && !move_now
            && let Some(old) = request_link(request)
        {
            link.operation = old.operation;
            link.operation_id = old.operation_id;
            match old.sync.get(&SyncGroup::Url) {
                Some(hash) => link.sync.insert(SyncGroup::Url, hash.clone()),
                None => link.sync.remove(&SyncGroup::Url),
            };
        }
        set_request_link(request, &link);
    });
    for group in picked(None) {
        copy_collection_group(&mut collection, spec, group);
    }

    let tags = request_tags(generated);
    let by_id = requests_by_id(spec);
    let mut created = vec![];
    for (id, operation) in &generated.origins {
        if !include.contains(format!("add:{operation}").as_str()) {
            continue;
        }
        let mut request = by_id[id].clone();
        let link = RequestLink {
            operation: operation.clone(),
            operation_id: planned.operation_ids.get(operation).cloned(),
            sync: request_hashes(&request),
        };
        set_request_link(&mut request, &link);
        created.push(request.id);
        let folder = tags
            .get(id)
            .and_then(|tag| folder_for(&mut collection.items, generated, tag));
        match folder {
            Some(folder) => folder.items.push(Item::Request(request)),
            None => collection.items.push(Item::Request(request)),
        }
    }
    link_collection(&mut collection, planned, spec);

    let delete = planned
        .orphaned
        .iter()
        .filter(|o| include.contains(o.key.as_str()))
        .map(|o| o.request)
        .collect();
    let examples = generated
        .imported
        .examples
        .iter()
        .filter(|e| created.contains(&e.example.request_id))
        .cloned()
        .collect();
    Applied {
        collection,
        created,
        updated,
        delete,
        examples,
    }
}

/// `group` of `request` replaced by the spec's.
fn copy_group(request: &mut Request, spec: &Request, group: SyncGroup) {
    match group {
        SyncGroup::Name => request.name.clone_from(&spec.name),
        SyncGroup::Url => {
            request.method.clone_from(&spec.method);
            request.url.clone_from(&spec.url);
            request.path_params.clone_from(&spec.path_params);
        }
        SyncGroup::Params => request.params.clone_from(&spec.params),
        SyncGroup::Headers => request.headers.clone_from(&spec.headers),
        SyncGroup::Body => request.body.clone_from(&spec.body),
        SyncGroup::Auth => request.auth.clone_from(&spec.auth),
        SyncGroup::Description => request.description.clone_from(&spec.description),
        SyncGroup::BaseUrl => {}
    }
}

/// `group` of `collection` replaced by the spec's; other variables are kept.
fn copy_collection_group(collection: &mut Collection, spec: &Collection, group: SyncGroup) {
    match group {
        SyncGroup::Name => collection.name.clone_from(&spec.name),
        SyncGroup::Description => collection.description.clone_from(&spec.description),
        SyncGroup::BaseUrl => {
            let value = spec.variables.iter().find(|v| v.key == "baseUrl");
            match (
                collection.variables.iter_mut().find(|v| v.key == "baseUrl"),
                value,
            ) {
                (Some(ours), Some(theirs)) => ours.value.clone_from(&theirs.value),
                (Some(ours), None) => ours.value.clear(),
                (None, Some(theirs)) => collection.variables.push(theirs.clone()),
                (None, None) => {}
            }
        }
        _ => {}
    }
}

/// The root folder of `items` linked to `tag`, else the one named `tag`.
fn target_folder<'a>(items: &'a [Item], tag: &str) -> Option<&'a Folder> {
    let folders = || {
        items.iter().filter_map(|i| match i {
            Item::Folder(f) => Some(f),
            Item::Request(_) => None,
        })
    };
    folders()
        .find(|f| folder_tag(f).as_deref() == Some(tag))
        .or_else(|| folders().find(|f| f.name == tag))
}

/// The folder for requests tagged `tag`: [`target_folder`] (linked to `tag`), or a new one
/// named after it, as the spec makes it; `None` when the spec has no folder for `tag`.
fn folder_for<'a>(
    items: &'a mut Vec<Item>,
    generated: &Generated,
    tag: &str,
) -> Option<&'a mut Folder> {
    let index = match target_folder(items, tag) {
        Some(found) => {
            let id = found.id;
            items
                .iter()
                .position(|i| matches!(i, Item::Folder(f) if f.id == id))?
        }
        None => {
            let mut folder = spec_collection(generated)
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Folder(f) if f.name == tag => Some(f.clone()),
                    _ => None,
                })?;
            folder.items.clear();
            items.push(Item::Folder(folder));
            items.len() - 1
        }
    };
    let Some(Item::Folder(folder)) = items.get_mut(index) else {
        return None;
    };
    set_folder_tag(folder, tag);
    Some(folder)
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

/// Requests of `ours` matched to a spec operation, the old operation of the moved ones, and
/// the warnings of the matching.
struct Matching {
    operations: HashMap<Id, String>,
    moved: HashMap<Id, String>,
    warnings: Vec<Diagnostic>,
}

/// Matches by `extra.openapi.operation` first, then linked requests whose operation is gone
/// by `operationId` (moved), then unlinked requests by method + URL with `{{baseUrl}}`
/// dropped and `:name` read as `{name}`; each operation matches once.
fn match_requests(
    ours: &Collection,
    spec_ops: &HashMap<String, &Request>,
    by_operation_id: &HashMap<&str, &str>,
) -> Matching {
    let requests = tree(&ours.items);
    let mut matching = Matching {
        operations: HashMap::new(),
        moved: HashMap::new(),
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
    for request in &requests {
        let Some(link) = request_link(request) else {
            continue;
        };
        if spec_ops.contains_key(&link.operation) {
            continue;
        }
        let Some(operation) = link
            .operation_id
            .as_deref()
            .and_then(|id| by_operation_id.get(id))
        else {
            continue;
        };
        if claimed.insert((*operation).to_owned()) {
            matching
                .operations
                .insert(request.id, (*operation).to_owned());
            matching.moved.insert(request.id, link.operation);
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

/// Three-way merge by group against the `base` hashes: a group the spec changed (and ours
/// does not already equal) is updated when ours still has the base, else a conflict (ours
/// changed too, or there is no base: never linked).
fn three_way(
    groups: &[SyncGroup],
    base: &BTreeMap<SyncGroup, String>,
    ours: impl Fn(SyncGroup) -> Value,
    theirs: impl Fn(SyncGroup) -> Value,
    key: &str,
    request: Option<Id>,
    name: &str,
) -> (Vec<SyncGroup>, Vec<SyncConflict>) {
    let mut updated = vec![];
    let mut conflicts = vec![];
    for &group in groups {
        let (ours, theirs) = (ours(group), theirs(group));
        let base = base.get(&group);
        if ours == theirs || base == Some(&group_hash(&theirs)) {
            continue;
        }
        if base == Some(&group_hash(&ours)) {
            updated.push(group);
        } else {
            conflicts.push(SyncConflict {
                key: format!("con:{key}:{}", group_name(group)),
                request,
                name: name.to_owned(),
                group,
                ours: preview(&ours),
                theirs: preview(&theirs),
            });
        }
    }
    (updated, conflicts)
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
        SyncGroup::Body => serde_json::to_value(&request.body).unwrap_or_default(),
        SyncGroup::Auth => serde_json::to_value(&request.auth).unwrap_or_default(),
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

/// The `operationId` of each operation of `root`, by operation key.
fn operation_ids(root: &Value) -> HashMap<String, String> {
    let Some(Value::Object(paths)) = root.get("paths") else {
        return HashMap::new();
    };
    paths
        .iter()
        .filter_map(|(path, item)| Some((path, item.as_object()?)))
        .flat_map(|(path, item)| {
            item.iter().filter_map(move |(method, op)| {
                let id = op.get("operationId")?.as_str()?;
                Some((operation_key(method, path), id.to_owned()))
            })
        })
        .collect()
}

/// The spec operation of each `operationId`, the first in spec order on a duplicate.
fn ops_by_id(planned: &Planned) -> HashMap<&str, &str> {
    let mut out = HashMap::new();
    for (_, operation) in &planned.generated.origins {
        if let Some(id) = planned.operation_ids.get(operation) {
            out.entry(id.as_str()).or_insert(operation.as_str());
        }
    }
    out
}

/// The tag of each generated request in a folder (folders are made from tags).
fn request_tags(generated: &Generated) -> HashMap<Id, String> {
    let tags: HashMap<Id, &String> = generated.tags.iter().map(|(id, t)| (*id, t)).collect();
    let mut out = HashMap::new();
    for item in &spec_collection(generated).items {
        if let Item::Folder(folder) = item
            && let Some(tag) = tags.get(&folder.id)
        {
            for request in tree(&folder.items) {
                out.insert(request.id, (*tag).clone());
            }
        }
    }
    out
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
