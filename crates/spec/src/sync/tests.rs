use std::collections::BTreeMap;

use sendrook_model::{Collection, Folder, Item, Request, SyncGroup};
use serde_json::{Value, json};

use super::*;
use crate::fixture::PETS_V1;
use crate::hash::{fnv1a64, group_hash};
use crate::link::{RequestLink, collection_link, folder_tag, request_link};

const SPEC_PATH: &str = "specs/pets.yaml";
const OPERATIONS: [&str; 3] = ["GET /pets", "POST /pets", "GET /pets/{id}"];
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

fn root() -> Value {
    crate::parse(PETS_V1).expect("PETS_V1 parses").0
}

fn source() -> SpecSource<'static> {
    SpecSource {
        path: SPEC_PATH,
        hash: format!("{:016x}", fnv1a64(PETS_V1.as_bytes())),
    }
}

/// The collection a plain Import of `PETS_V1` makes (no `extra.openapi`).
fn imported() -> Collection {
    let mut imported = sendrook_import::openapi::from_value(&root()).expect("import");
    imported.collections.remove(0)
}

fn add_keys(planned: &Planned) -> Vec<String> {
    planned.added.iter().map(|a| a.key.clone()).collect()
}

fn generated() -> (Planned, Applied) {
    let planned = plan(&root(), &source(), None).expect("plan");
    let applied = apply(None, &planned, &add_keys(&planned), &[]).expect("apply");
    (planned, applied)
}

fn requests(items: &[Item]) -> Vec<&Request> {
    let mut out = vec![];
    for item in items {
        match item {
            Item::Request(r) => out.push(r),
            Item::Folder(f) => out.extend(requests(&f.items)),
        }
    }
    out
}

fn folders(items: &[Item]) -> Vec<&Folder> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Folder(f) => Some(f),
            Item::Request(_) => None,
        })
        .collect()
}

fn first_folder_mut(c: &mut Collection) -> &mut Folder {
    c.items
        .iter_mut()
        .find_map(|i| match i {
            Item::Folder(f) => Some(f),
            Item::Request(_) => None,
        })
        .expect("folder")
}

/// `c` as JSON without ids and without the `openapi` key of `extra`.
fn without_ids(c: &Collection) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(map) => {
                map.remove("id");
                map.remove("openapi");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(c).expect("json");
    strip(&mut v);
    v
}

/// Whether the JSON form of `value` has a string leaf equal to `text`.
fn mentions(value: &impl serde::Serialize, text: &str) -> bool {
    fn walk(v: &Value, text: &str) -> bool {
        match v {
            Value::String(s) => s == text,
            Value::Array(items) => items.iter().any(|i| walk(i, text)),
            Value::Object(map) => map.values().any(|i| walk(i, text)),
            _ => false,
        }
    }
    walk(&serde_json::to_value(value).expect("json"), text)
}

fn get_pet(folder: &Folder) -> Request {
    requests(&folder.items)
        .into_iter()
        .find(|r| r.name == "Get pet")
        .expect("Get pet")
        .clone()
}

fn sync_keys(sync: &BTreeMap<SyncGroup, String>) -> Vec<SyncGroup> {
    sync.keys().copied().collect()
}

#[test]
fn ac14_a_plan_of_new_collection_adds_every_operation() {
    let planned = plan(&root(), &source(), None).expect("plan");
    assert_eq!(planned.spec_path, SPEC_PATH);
    assert_eq!(planned.spec_hash, source().hash);
    // "`added` theo thứ tự `operations()`" (› Model, `SyncPlan` order).
    assert_eq!(
        add_keys(&planned),
        ["add:GET /pets", "add:POST /pets", "add:GET /pets/{id}"]
    );
    for entry in &planned.added {
        assert_eq!(entry.folder.as_deref(), Some("pets"), "{entry:?}");
    }
    // `collection None` / `spec_revision` are `SyncPlan` fields the engine fills; the
    // pure plan carries the `collection_name` source: the generated collection.
    assert_eq!(planned.generated.imported.collections[0].name, "Pets API");
    assert!(planned.updated.is_empty());
    assert!(planned.conflicts.is_empty());
    assert!(planned.moved.is_empty());
    assert!(planned.orphaned.is_empty());
    assert!(planned.warnings.is_empty(), "{:?}", planned.warnings);
    assert_eq!(planned.unchanged, 0);
    // A generate plan has `relink false` (AC-14.g).
    assert!(!planned.relink);
}

#[test]
fn ac14_b_apply_generates_the_imported_collection() {
    let (_, applied) = generated();
    let c = &applied.collection;
    assert_eq!(c.name, "Pets API");
    let base = c.variables.iter().find(|v| v.key == "baseUrl");
    assert_eq!(
        base.map(|v| v.value.as_str()),
        Some("https://pets.example.test/v1")
    );
    let names: Vec<&str> = folders(&c.items).iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["pets"]);
    let get_pet = requests(&c.items)
        .into_iter()
        .find(|r| r.name == "Get pet")
        .expect("Get pet");
    assert_eq!(get_pet.url, "{{baseUrl}}/pets/:id");
    assert_eq!(without_ids(c), without_ids(&imported()));
}

#[test]
fn ac14_c_apply_writes_links_of_collection_folder_and_requests() {
    let (planned, applied) = generated();
    let c = &applied.collection;

    let link = collection_link(c).expect("collection link");
    assert_eq!(link.spec, SPEC_PATH);
    assert_eq!(link.spec_hash, planned.spec_hash);
    assert_eq!(sync_keys(&link.sync), COLLECTION_GROUPS);
    let raw = &c.extra["openapi"];
    assert_eq!(raw["spec"], json!(SPEC_PATH));
    assert_eq!(raw["spec_hash"], json!(planned.spec_hash));
    let raw_keys: Vec<&str> = raw["sync"]
        .as_object()
        .expect("sync object")
        .keys()
        .map(String::as_str)
        .collect();
    for key in ["name", "description", "base_url"] {
        assert!(raw_keys.contains(&key), "{raw_keys:?}");
    }
    assert_eq!(raw_keys.len(), 3);

    let tags: Vec<Option<String>> = folders(&c.items).iter().map(|f| folder_tag(f)).collect();
    assert_eq!(tags, [Some("pets".to_owned())]);
    assert_eq!(
        folders(&c.items)[0].extra["openapi"],
        json!({"tag": "pets"})
    );

    let links: Vec<RequestLink> = requests(&c.items)
        .iter()
        .map(|r| request_link(r).expect("request link"))
        .collect();
    let mut ops: Vec<&str> = links.iter().map(|l| l.operation.as_str()).collect();
    ops.sort_unstable();
    let mut want = OPERATIONS;
    want.sort_unstable();
    assert_eq!(ops, want);
    for (link, r) in links.iter().zip(requests(&c.items)) {
        assert_eq!(sync_keys(&link.sync), REQUEST_GROUPS);
        assert_eq!(r.extra["openapi"]["operation"], json!(link.operation));
        assert_eq!(
            r.extra["openapi"]["sync"]
                .as_object()
                .expect("sync object")
                .len(),
            7
        );
        // Canonical JSON of each group (› Hash).
        let rows = |rows: &[sendrook_model::KeyValue]| -> Value {
            rows.iter()
                .map(|kv| json!([kv.key, kv.value, kv.enabled, kv.description]))
                .collect()
        };
        let path_params: Vec<&str> = r.path_params.iter().map(|p| p.key.as_str()).collect();
        let want = BTreeMap::from([
            (SyncGroup::Name, json!(r.name)),
            (SyncGroup::Url, json!([r.method, r.url, path_params])),
            (SyncGroup::Params, rows(&r.params)),
            (SyncGroup::Headers, rows(&r.headers)),
            (
                SyncGroup::Body,
                serde_json::to_value(&r.body).expect("body"),
            ),
            (
                SyncGroup::Auth,
                serde_json::to_value(&r.auth).expect("auth"),
            ),
            (SyncGroup::Description, json!(r.description)),
        ]);
        for (group, value) in want {
            assert_eq!(link.sync[&group], group_hash(&value), "{group:?}");
        }
    }
}

#[test]
fn ac19_g_params_hash_of_list_pets() {
    let (_, applied) = generated();
    let list = requests(&applied.collection.items)
        .into_iter()
        .find(|r| r.name == "List pets")
        .expect("List pets");
    // Canonical JSON of `params`: `[[key, value, enabled, description]]`, `None` → `null`.
    let canonical: Value = list
        .params
        .iter()
        .map(|kv| json!([kv.key, kv.value, kv.enabled, kv.description]))
        .collect();
    assert_eq!(canonical, json!([["limit", "", false, null]]));
    assert_eq!(group_hash(&canonical), "203f3cab1f97dd42");
    // AC-19.f vectors and the 16-hex form.
    assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
    assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    let h = group_hash(&canonical);
    assert!(
        h.len() == 16 && h.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{h}"
    );
    assert_eq!(
        group_hash(&json!("a")),
        format!("{:016x}", fnv1a64(b"\"a\""))
    );
    let link = request_link(list).expect("link");
    assert_eq!(link.sync[&SyncGroup::Params], "203f3cab1f97dd42");
}

#[test]
fn ac14_d_apply_keeps_the_list_pets_example() {
    let (_, applied) = generated();
    // The `200` example of `List pets` is the only example of the spec (AC-14.d).
    let list = requests(&applied.collection.items)
        .into_iter()
        .find(|r| r.name == "List pets")
        .expect("List pets");
    assert_eq!(applied.examples.len(), 1);
    assert_eq!(applied.examples[0].example.request_id, list.id);
    assert_eq!(applied.examples[0].example.response.status, 200);
}

#[test]
fn ac14_e_apply_reports_the_created_requests() {
    let (_, applied) = generated();
    // `created` = the 3 request ids of the new collection, in any order.
    let mut ids: Vec<String> = requests(&applied.collection.items)
        .iter()
        .map(|r| r.id.to_string())
        .collect();
    let mut created: Vec<String> = applied.created.iter().map(Id::to_string).collect();
    ids.sort();
    created.sort();
    assert_eq!(ids.len(), 3);
    assert_eq!(created, ids);
    assert!(applied.updated.is_empty());
    assert!(applied.delete.is_empty());
}

#[test]
fn ac14_f_generating_twice_makes_a_second_collection() {
    let (_, first) = generated();
    let (_, second) = generated();
    // The `pets-api-2` file slug is picked by the engine when it writes the collection;
    // purely, a second generate yields a second, distinct collection.
    assert_ne!(first.collection.id, second.collection.id);
    assert_eq!(second.collection.name, "Pets API");
}

#[test]
fn ac14_g_nothing_selected_without_relink() {
    let planned = plan(&root(), &source(), None).expect("plan");
    assert!(!planned.relink);
    // `apply` returns no collection, so the engine has nothing to write (no file changes).
    assert_eq!(
        apply(None, &planned, &[], &[]).unwrap_err(),
        SpecError::NothingSelected
    );
    let key = "add:DELETE /pets".to_owned();
    assert_eq!(
        apply(None, &planned, std::slice::from_ref(&key), &[]).unwrap_err(),
        SpecError::UnknownItem { key }
    );
}

#[test]
fn ac14_h_importer_warnings_come_first() {
    let mut root = root();
    root["components"] = json!({"securitySchemes": {"oidc": {
        "type": "openIdConnect",
        "openIdConnectUrl": "https://id.example.test/.well-known/openid-configuration"
    }}});
    root["paths"]["/pets"]["get"]["security"] = json!([{"oidc": []}]);

    let planned = plan(&root, &source(), None).expect("plan");
    assert!(
        planned
            .warnings
            .iter()
            .any(|w| mentions(w, "import.auth_unsupported")),
        "{:?}",
        planned.warnings
    );

    // With a duplicate link the sync warning follows the importer's.
    let (_, applied) = generated();
    let mut c = applied.collection;
    let folder = first_folder_mut(&mut c);
    let mut copy = get_pet(folder);
    copy.id = Id::new();
    folder.items.push(Item::Request(copy));
    let planned = plan(&root, &source(), Some(&c)).expect("plan");
    let position = |code: &str| planned.warnings.iter().position(|w| mentions(w, code));
    let import = position("import.auth_unsupported").expect("importer warning");
    let sync = position("spec.sync_duplicate_link").expect("sync warning");
    assert!(import < sync, "{:?}", planned.warnings);
}

#[test]
fn ac18_a_plain_import_matches_by_method_and_url() {
    let c = imported();
    let planned = plan(&root(), &source(), Some(&c)).expect("plan");
    assert_eq!(planned.unchanged, 3);
    assert!(planned.added.is_empty());
    assert!(planned.updated.is_empty());
    assert!(planned.conflicts.is_empty());
    assert!(planned.moved.is_empty());
    assert!(planned.orphaned.is_empty());
    assert!(planned.relink);
}

#[test]
fn ac18_b_relink_writes_links_with_nothing_selected() {
    let c = imported();
    let planned = plan(&root(), &source(), Some(&c)).expect("plan");
    let applied = apply(Some(&c), &planned, &[], &[]).expect("relink");
    let linked = &applied.collection;

    let link = collection_link(linked).expect("collection link");
    assert_eq!(link.spec, SPEC_PATH);
    assert_eq!(link.spec_hash, source().hash);
    // Every request is linked to its operation (any order).
    let mut ops: Vec<String> = requests(&linked.items)
        .iter()
        .map(|r| {
            let link = request_link(r).expect("request link");
            assert_eq!(sync_keys(&link.sync), REQUEST_GROUPS);
            link.operation
        })
        .collect();
    ops.sort();
    let mut want = OPERATIONS.map(String::from);
    want.sort();
    assert_eq!(ops, want);

    let again = plan(&root(), &source(), Some(linked)).expect("plan");
    assert!(!again.relink);
}

#[test]
fn ac18_c_rename_before_linking_is_a_name_conflict() {
    let mut c = imported();
    let folder = first_folder_mut(&mut c);
    let id = folder
        .items
        .iter_mut()
        .find_map(|i| match i {
            Item::Request(r) if r.name == "Get pet" => {
                r.name = "Pet".into();
                Some(r.id)
            }
            _ => None,
        })
        .expect("Get pet");

    let planned = plan(&root(), &source(), Some(&c)).expect("plan");
    let keys: Vec<&str> = planned.conflicts.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(keys, [format!("con:{id}:name")]);
    let conflict = &planned.conflicts[0];
    assert_eq!(conflict.request, Some(id));
    assert_eq!(conflict.group, SyncGroup::Name);
    // `unchanged` = matched requests with no `upd:`/`con:`/`mov:` entry (› Model, `SyncPlan`).
    assert_eq!(planned.unchanged, 2);
}

#[test]
fn ac18_d_duplicate_link_warns_and_skips_the_second_request() {
    let (_, applied) = generated();
    let mut c = applied.collection;
    let folder = first_folder_mut(&mut c);
    let mut copy = get_pet(folder);
    copy.id = Id::new();
    copy.name = "Get pet again".into();
    let second = copy.id;
    folder.items.push(Item::Request(copy));

    let planned = plan(&root(), &source(), Some(&c)).expect("plan");
    // One `spec.sync_duplicate_link {operation: "GET /pets/{id}"}` warning.
    let dup = planned
        .warnings
        .iter()
        .filter(|w| mentions(w, "spec.sync_duplicate_link"))
        .inspect(|w| assert!(mentions(w, "GET /pets/{id}"), "{w:?}"))
        .count();
    assert_eq!(dup, 1, "{:?}", planned.warnings);
    assert!(planned.updated.is_empty());
    assert!(planned.orphaned.is_empty());
    let second = second.to_string();
    assert!(planned.conflicts.iter().all(|k| !k.key.contains(&second)));
    // `unchanged` = matched requests with no `upd:`/`con:`/`mov:` entry; the skipped
    // duplicate matches no operation, so only the three linked requests count.
    assert_eq!(planned.unchanged, 3);
}
