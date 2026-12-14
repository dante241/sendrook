use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Auth, Body, Collection, Extra, Folder, Item, KeyValue,
    RawLang, Request, SyncGroup, Variable,
};
use serde_json::{Value, json};

use super::*;
use crate::fixture::{PETS_V1, PETS_V2, PETS_V3};
use crate::hash::fnv1a64;
use crate::link::{folder_tag, request_link};

const SPEC_PATH: &str = "specs/pets.yaml";

fn root(text: &str) -> Value {
    crate::parse(text).expect("spec parses").0
}

fn source(text: &str) -> SpecSource<'static> {
    SpecSource {
        path: SPEC_PATH,
        hash: format!("{:016x}", fnv1a64(text.as_bytes())),
    }
}

fn preview(text: &str, c: &Collection) -> Planned {
    plan(&root(text), &source(text), Some(c)).expect("plan")
}

/// "Mặc định UI: `include` = mọi `add:`/`upd:`/`mov:`, `theirs` = `[]`" (› Khoá của plan).
fn default_include(p: &Planned) -> Vec<String> {
    p.added
        .iter()
        .map(|a| a.key.clone())
        .chain(p.updated.iter().map(|u| u.key.clone()))
        .chain(p.moved.iter().map(|m| m.key.clone()))
        .collect()
}

fn commit_default(text: &str, c: &Collection) -> Collection {
    let p = preview(text, c);
    apply(Some(c), &p, &default_include(&p), &[])
        .expect("apply")
        .collection
}

fn generated(text: &str) -> Collection {
    let p = plan(&root(text), &source(text), None).expect("plan");
    let keys: Vec<String> = p.added.iter().map(|a| a.key.clone()).collect();
    apply(None, &p, &keys, &[]).expect("apply").collection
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

fn folders(c: &Collection) -> Vec<&Folder> {
    c.items
        .iter()
        .filter_map(|i| match i {
            Item::Folder(f) => Some(f),
            Item::Request(_) => None,
        })
        .collect()
}

fn named<'a>(c: &'a Collection, name: &str) -> &'a Request {
    requests(&c.items)
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("request {name}"))
}

fn by_id(c: &Collection, id: Id) -> &Request {
    requests(&c.items)
        .into_iter()
        .find(|r| r.id == id)
        .expect("request by id")
}

fn by_id_mut(items: &mut [Item], id: Id) -> Option<&mut Request> {
    for item in items {
        match item {
            Item::Request(r) if r.id == id => return Some(r),
            Item::Request(_) => {}
            Item::Folder(f) => {
                if let Some(r) = by_id_mut(&mut f.items, id) {
                    return Some(r);
                }
            }
        }
    }
    None
}

fn edit(c: &mut Collection, id: Id, f: impl FnOnce(&mut Request)) {
    f(by_id_mut(&mut c.items, id).expect("request"));
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn base_url(c: &Collection) -> &str {
    c.variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map_or("", |v| v.value.as_str())
}

const SCRIPT: &str = r#"pm.test("ok", () => {})"#;

/// Ids of the requests of scenario S (named as generated from `PETS_V1`).
struct Ids {
    list: Id,
    create: Id,
    get: Id,
}

/// Kịch bản S, in memory: `generate(PETS_V1)` + every key, then the user renames
/// `List pets` → `All pets`, adds header `X-Trace: 1` (on) to `Get pet`, adds post-response
/// script `pm.test("ok", () => {})` to `Create pet`, renames folder `pets` → `Pet ops`, adds
/// collection variable `token = abc`. The spec is then `PETS_V2`.
fn scenario_s() -> (Collection, Ids) {
    let mut c = generated(PETS_V1);
    let ids = Ids {
        list: named(&c, "List pets").id,
        create: named(&c, "Create pet").id,
        get: named(&c, "Get pet").id,
    };
    edit(&mut c, ids.list, |r| r.name = "All pets".into());
    edit(&mut c, ids.get, |r| {
        r.headers.push(KeyValue::new("X-Trace", "1"))
    });
    edit(&mut c, ids.create, |r| {
        r.scripts.post_response = SCRIPT.into()
    });
    for item in &mut c.items {
        if let Item::Folder(f) = item {
            f.name = "Pet ops".into();
        }
    }
    c.variables.push(var("token", "abc"));
    (c, ids)
}

/// Kịch bản S′: kịch bản S after the default commit; the spec is then `PETS_V3`.
fn scenario_s_prime() -> (Collection, Ids) {
    let (c, ids) = scenario_s();
    (commit_default(PETS_V2, &c), ids)
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn ac15_a_updated_is_list_pets_params_and_collection_base_url() {
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    let keys = sorted(p.updated.iter().map(|u| u.key.clone()).collect());
    assert_eq!(
        keys,
        sorted(vec![format!("upd:{}", ids.list), "upd:collection".into()])
    );
    for u in &p.updated {
        if u.key == "upd:collection" {
            assert_eq!(u.request, None);
            assert_eq!(u.groups, [SyncGroup::BaseUrl]);
        } else {
            assert_eq!(u.request, Some(ids.list));
            assert_eq!(u.groups, [SyncGroup::Params]);
        }
    }
}

#[test]
fn ac15_b_conflicts_are_list_pets_name_and_get_pet_headers() {
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    let keys = sorted(p.conflicts.iter().map(|c| c.key.clone()).collect());
    assert_eq!(
        keys,
        sorted(vec![
            format!("con:{}:name", ids.list),
            format!("con:{}:headers", ids.get)
        ])
    );
    let name = p
        .conflicts
        .iter()
        .find(|c| c.group == SyncGroup::Name)
        .expect("name conflict");
    assert_eq!(name.request, Some(ids.list));
    assert_eq!(name.ours, "All pets");
    assert_eq!(name.theirs, "List all pets");
    let headers = p
        .conflicts
        .iter()
        .find(|c| c.group == SyncGroup::Headers)
        .expect("headers conflict");
    assert_eq!(headers.request, Some(ids.get));
}

#[test]
fn ac15_c_added_orphaned_moved_unchanged() {
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    assert_eq!(p.added.len(), 1, "{:?}", p.added);
    assert_eq!(p.added[0].key, "add:DELETE /pets/{id}");
    assert_eq!(p.added[0].folder.as_deref(), Some("Pet ops"));
    assert_eq!(p.orphaned.len(), 1, "{:?}", p.orphaned);
    assert_eq!(p.orphaned[0].key, format!("del:{}", ids.create));
    assert_eq!(p.orphaned[0].request, ids.create);
    assert_eq!(p.orphaned[0].operation, "POST /pets");
    assert!(p.moved.is_empty());
    assert_eq!(p.unchanged, 0);
}

#[test]
fn ac15_d_default_commit_keeps_name_and_updates_params() {
    let (c, ids) = scenario_s();
    let after = commit_default(PETS_V2, &c);
    let list = by_id(&after, ids.list);
    assert_eq!(list.name, "All pets");
    let limit = list
        .params
        .iter()
        .find(|p| p.key == "limit")
        .expect("limit");
    assert!(limit.enabled);
    let offset = list
        .params
        .iter()
        .find(|p| p.key == "offset")
        .expect("offset");
    assert!(!offset.enabled);
}

#[test]
fn ac15_e_default_commit_keeps_get_pet_headers() {
    let (c, ids) = scenario_s();
    let after = commit_default(PETS_V2, &c);
    let headers: Vec<(&str, &str, bool)> = by_id(&after, ids.get)
        .headers
        .iter()
        .map(|h| (h.key.as_str(), h.value.as_str(), h.enabled))
        .collect();
    assert_eq!(headers, [("X-Trace", "1", true)]);
}

#[test]
fn ac15_f_default_commit_keeps_orphan_adds_delete_pet_and_base_url() {
    let (c, ids) = scenario_s();
    let after = commit_default(PETS_V2, &c);
    assert_eq!(by_id(&after, ids.create).scripts.post_response, SCRIPT);
    let folder = folders(&after)
        .into_iter()
        .find(|f| f.name == "Pet ops")
        .expect("Pet ops");
    let delete = requests(&folder.items)
        .into_iter()
        .find(|r| r.name == "Delete pet")
        .expect("Delete pet in Pet ops");
    assert_eq!(delete.method, "DELETE");
    assert_eq!(delete.url, "{{baseUrl}}/pets/:id");
    assert_eq!(base_url(&after), "https://pets.example.test/v2");
}

#[test]
fn ac15_g_default_commit_keeps_user_data_ids_and_order() {
    let (mut c, ids) = scenario_s();
    let assertion = Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: Extra::new(),
    };
    edit(&mut c, ids.list, |r| {
        r.assertions.push(assertion.clone());
        r.settings.timeout_ms = Some(5000);
    });
    let p = preview(PETS_V2, &c);
    let applied = apply(Some(&c), &p, &default_include(&p), &[]).expect("apply");
    let after = &applied.collection;
    let list = by_id(after, ids.list);
    assert_eq!(list.assertions, [assertion]);
    assert_eq!(list.settings.timeout_ms, Some(5000));
    for before in requests(&c.items) {
        let now = by_id(after, before.id);
        assert_eq!(now.scripts, before.scripts);
        assert_eq!(now.assertions, before.assertions);
        assert_eq!(now.settings, before.settings);
    }
    // Ids and order of the requests already there are unchanged.
    let old: Vec<Id> = requests(&c.items).iter().map(|r| r.id).collect();
    let kept: Vec<Id> = requests(&after.items)
        .iter()
        .map(|r| r.id)
        .filter(|id| old.contains(id))
        .collect();
    assert_eq!(kept, old);
    // "giữ ... example": no example is written for a request that was already there.
    assert!(
        applied
            .examples
            .iter()
            .all(|e| !old.contains(&e.example.request_id))
    );
    let token = after
        .variables
        .iter()
        .find(|v| v.key == "token")
        .expect("token");
    assert_eq!(token.value, "abc");
}

#[test]
fn ac15_h_preview_after_commit_is_unchanged_three() {
    let (c, ids) = scenario_s();
    let after = commit_default(PETS_V2, &c);
    let p = preview(PETS_V2, &after);
    assert!(p.added.is_empty(), "{:?}", p.added);
    assert!(p.updated.is_empty(), "{:?}", p.updated);
    assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
    assert!(p.moved.is_empty(), "{:?}", p.moved);
    assert_eq!(p.orphaned.len(), 1);
    assert_eq!(p.orphaned[0].request, ids.create);
    assert_eq!(p.unchanged, 3);
    assert!(!p.relink);
}

#[test]
fn ac15_i_unchanged_spec_previews_only_unchanged() {
    // Spec untouched since the sync, no user edit.
    let c = generated(PETS_V1);
    // Spec untouched since the sync, with the user edits of kịch bản S (user-only changes).
    let (edited, _) = scenario_s();
    for c in [&c, &edited] {
        let p = preview(PETS_V1, c);
        assert!(p.added.is_empty(), "{:?}", p.added);
        assert!(p.updated.is_empty(), "{:?}", p.updated);
        assert!(p.conflicts.is_empty(), "{:?}", p.conflicts);
        assert!(p.moved.is_empty(), "{:?}", p.moved);
        assert!(p.orphaned.is_empty(), "{:?}", p.orphaned);
        assert_eq!(p.unchanged, 3);
    }
}

#[test]
fn ac16_a_theirs_get_pet_headers_takes_the_spec_headers() {
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    let theirs = [format!("con:{}:headers", ids.get)];
    let after = apply(Some(&c), &p, &default_include(&p), &theirs)
        .expect("apply")
        .collection;
    let get = by_id(&after, ids.get);
    let version = get
        .headers
        .iter()
        .find(|h| h.key == "X-Api-Version")
        .expect("X-Api-Version");
    assert!(version.enabled);
    assert!(get.headers.iter().all(|h| h.key != "X-Trace"));
    assert_eq!(by_id(&after, ids.list).name, "All pets");
}

#[test]
fn ac16_b_theirs_list_pets_name_takes_the_spec_name() {
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    let theirs = [format!("con:{}:name", ids.list)];
    let after = apply(Some(&c), &p, &default_include(&p), &theirs)
        .expect("apply")
        .collection;
    assert_eq!(by_id(&after, ids.list).name, "List all pets");
}

#[test]
fn ac16_c_included_orphan_goes_to_applied_delete() {
    // "`del:` → `Applied.delete`" (PLAN, T8b `apply`).
    let (c, ids) = scenario_s();
    let p = preview(PETS_V2, &c);
    let mut include = default_include(&p);
    include.push(format!("del:{}", ids.create));
    let applied = apply(Some(&c), &p, &include, &[]).expect("apply");
    assert_eq!(applied.delete, [ids.create]);
}

#[test]
fn ac16_d_unknown_key_is_rejected() {
    let (c, _) = scenario_s();
    let p = preview(PETS_V2, &c);
    let bogus = "upd:not-a-key".to_owned();
    let mut include = default_include(&p);
    include.push(bogus.clone());
    let err = apply(Some(&c), &p, &include, &[]).expect_err("unknown include");
    assert!(
        matches!(err, SpecError::UnknownItem { ref key } if *key == bogus),
        "{err:?}"
    );
    let err = apply(
        Some(&c),
        &p,
        &default_include(&p),
        std::slice::from_ref(&bogus),
    )
    .expect_err("unknown theirs");
    assert!(
        matches!(err, SpecError::UnknownItem { ref key } if *key == bogus),
        "{err:?}"
    );
}

#[test]
fn ac17_a_renamed_path_param_is_moved() {
    let (c, ids) = scenario_s_prime();
    let delete = named(&c, "Delete pet").id;
    let p = preview(PETS_V3, &c);
    let mut moved: Vec<(String, Id, &str, &str)> = p
        .moved
        .iter()
        .map(|m| (m.key.clone(), m.request, m.from.as_str(), m.to.as_str()))
        .collect();
    moved.sort();
    let mut want = vec![
        (
            format!("mov:{}", ids.get),
            ids.get,
            "GET /pets/{id}",
            "GET /pets/{petId}",
        ),
        (
            format!("mov:{delete}"),
            delete,
            "DELETE /pets/{id}",
            "DELETE /pets/{petId}",
        ),
    ];
    want.sort();
    assert_eq!(moved, want);
    for a in &p.added {
        assert!(!a.operation.contains("/pets/{petId}"), "{a:?}");
    }
    for o in &p.orphaned {
        assert!(o.request != ids.get && o.request != delete, "{o:?}");
    }
    for u in &p.updated {
        if u.request == Some(ids.get) || u.request == Some(delete) {
            assert!(!u.groups.contains(&SyncGroup::Url), "{u:?}");
        }
    }
}

#[test]
fn ac17_b_moved_commit_applies_url_and_operation_and_keeps_user_edits() {
    let (c, ids) = scenario_s_prime();
    let delete = named(&c, "Delete pet").id;
    let after = commit_default(PETS_V3, &c);
    for (id, op) in [
        (ids.get, "GET /pets/{petId}"),
        (delete, "DELETE /pets/{petId}"),
    ] {
        let r = by_id(&after, id);
        assert_eq!(r.url, "{{baseUrl}}/pets/:petId");
        assert_eq!(request_link(r).expect("link").operation, op);
    }
    let get = by_id(&after, ids.get);
    assert!(
        get.headers
            .iter()
            .any(|h| h.key == "X-Trace" && h.value == "1")
    );
    assert_eq!(by_id(&after, ids.create).scripts.post_response, SCRIPT);
}

#[test]
fn ac17_c_added_goes_to_the_renamed_linked_folder() {
    let (c, _) = scenario_s();
    let p = preview(PETS_V2, &c);
    assert_eq!(p.added[0].folder.as_deref(), Some("Pet ops"));
    let after = commit_default(PETS_V2, &c);
    let folder = folders(&after)
        .into_iter()
        .find(|f| requests(&f.items).iter().any(|r| r.name == "Delete pet"))
        .expect("folder of Delete pet");
    assert_eq!(folder.name, "Pet ops");
    assert_eq!(folder_tag(folder).as_deref(), Some("pets"));
    assert_eq!(folders(&after).len(), 1);
}

#[test]
fn ac17_d_new_tag_creates_a_folder_named_after_it() {
    // `PETS_V2` with `DELETE /pets/{id}` (the last `tags: [pets]`) tagged `admin`.
    let at = PETS_V2.rfind("tags: [pets]").expect("tag");
    let spec = format!("{}tags: [admin]{}", &PETS_V2[..at], &PETS_V2[at + 12..]);
    let (c, _) = scenario_s();
    let after = commit_default(&spec, &c);
    let folder = folders(&after)
        .into_iter()
        .find(|f| f.name == "admin")
        .expect("admin folder");
    assert_eq!(folder_tag(folder).as_deref(), Some("admin"));
    assert!(
        requests(&folder.items)
            .iter()
            .any(|r| r.name == "Delete pet")
    );
}

/// The canonical JSON of a request group (› Hash).
fn group_value(r: &Request, group: SyncGroup) -> Value {
    let rows = |rows: &[KeyValue]| -> Value {
        rows.iter()
            .map(|kv| json!([kv.key, kv.value, kv.enabled, kv.description]))
            .collect()
    };
    match group {
        SyncGroup::Name => json!(r.name),
        SyncGroup::Url => {
            let names: Vec<&str> = r.path_params.iter().map(|p| p.key.as_str()).collect();
            json!([r.method, r.url, names])
        }
        SyncGroup::Params => rows(&r.params),
        SyncGroup::Headers => rows(&r.headers),
        SyncGroup::Body => serde_json::to_value(&r.body).expect("body"),
        SyncGroup::Auth => serde_json::to_value(&r.auth).expect("auth"),
        SyncGroup::Description => json!(r.description),
        SyncGroup::BaseUrl => unreachable!("collection group"),
    }
}

/// Deterministic loop over the 8 groups: the user edits group X (of `Get pet`, or the
/// collection `baseUrl`), the spec becomes `PETS_V2`, default commit → X still holds the
/// edit, and a new preview reports nothing on X (base = spec hash, kept conflicts too).
#[test]
fn every_group_edit_survives_a_default_sync() {
    let groups = [
        SyncGroup::Name,
        SyncGroup::Url,
        SyncGroup::Params,
        SyncGroup::Headers,
        SyncGroup::Body,
        SyncGroup::Auth,
        SyncGroup::Description,
        SyncGroup::BaseUrl,
    ];
    for group in groups {
        let mut c = generated(PETS_V1);
        let get = named(&c, "Get pet").id;
        match group {
            SyncGroup::BaseUrl => {
                c.variables
                    .iter_mut()
                    .find(|v| v.key == "baseUrl")
                    .expect("baseUrl")
                    .value = "http://127.0.0.1:1".into();
            }
            _ => edit(&mut c, get, |r| match group {
                SyncGroup::Name => r.name = "Fetch pet".into(),
                SyncGroup::Url => r.url = "{{baseUrl}}/pets/:id?verbose=1".into(),
                SyncGroup::Params => r.params.push(KeyValue::new("q", "x")),
                SyncGroup::Headers => r.headers.push(KeyValue::new("X-Trace", "1")),
                SyncGroup::Body => {
                    r.body = Body::Raw {
                        lang: RawLang::Json,
                        text: "{}".into(),
                        extra: Extra::new(),
                    }
                }
                SyncGroup::Auth => r.auth = Auth::None,
                SyncGroup::Description => r.description = "mine".into(),
                SyncGroup::BaseUrl => unreachable!(),
            }),
        }
        let edited = c.clone();
        let p = preview(PETS_V2, &c);
        assert!(
            p.updated.iter().all(|u| !(u.groups.contains(&group)
                && (u.request == Some(get)
                    || (group == SyncGroup::BaseUrl && u.request.is_none())))),
            "{group:?}: {:?}",
            p.updated
        );
        let after = commit_default(PETS_V2, &c);
        if group == SyncGroup::BaseUrl {
            assert_eq!(base_url(&after), base_url(&edited), "{group:?}");
        } else {
            assert_eq!(
                group_value(by_id(&after, get), group),
                group_value(by_id(&edited, get), group),
                "{group:?}"
            );
        }
        let again = preview(PETS_V2, &after);
        let target = if group == SyncGroup::BaseUrl {
            None
        } else {
            Some(get)
        };
        assert!(
            again
                .updated
                .iter()
                .all(|u| u.request != target || !u.groups.contains(&group)),
            "{group:?}: {:?}",
            again.updated
        );
        assert!(
            again
                .conflicts
                .iter()
                .all(|c| c.request != target || c.group != group),
            "{group:?}: {:?}",
            again.conflicts
        );
    }
}
