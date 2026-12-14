//! AC-15.a–i, AC-16.a–d, AC-17.a–d, AC-18.a–d: three-way sync of a linked collection
//! (scenario S / S′), conflict choices, orphans, moves, and linking a plain import.

use sendrook_model::{Id, Item, KeyValue, ParentRef, SyncGroup, SyncPlan};
use serde_json::json;

use super::support::*;

fn names(params: &[KeyValue]) -> Vec<(&str, &str, bool)> {
    params
        .iter()
        .map(|p| (p.key.as_str(), p.value.as_str(), p.enabled))
        .collect()
}

fn base_url(fx: &Fx, collection: Id) -> String {
    fx.collection(collection)
        .variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map(|v| v.value.clone())
        .unwrap_or_default()
}

fn all_empty(plan: &SyncPlan) -> bool {
    plan.added.is_empty()
        && plan.updated.is_empty()
        && plan.conflicts.is_empty()
        && plan.moved.is_empty()
        && plan.orphaned.is_empty()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_scenario_s_updates_params_and_base_url() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let updated: Vec<(String, Option<Id>, Vec<SyncGroup>)> = plan
        .updated
        .iter()
        .map(|u| (u.key.clone(), u.request, u.groups.clone()))
        .collect();
    assert_eq!(
        updated,
        [
            (
                format!("upd:{}", s.list),
                Some(s.list),
                vec![SyncGroup::Params]
            ),
            ("upd:collection".into(), None, vec![SyncGroup::BaseUrl]),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_scenario_s_conflicts_on_name_and_headers() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let keys: Vec<&str> = plan.conflicts.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            format!("con:{}:name", s.list),
            format!("con:{}:headers", s.get)
        ]
    );
    let name = &plan.conflicts[0];
    assert_eq!(name.group, SyncGroup::Name);
    assert_eq!(
        (name.ours.as_str(), name.theirs.as_str()),
        ("All pets", "List all pets")
    );
    assert_eq!(plan.conflicts[1].group, SyncGroup::Headers);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_scenario_s_adds_delete_into_the_renamed_folder_orphans_create() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let added: Vec<(&str, Option<&str>)> = plan
        .added
        .iter()
        .map(|a| (a.key.as_str(), a.folder.as_deref()))
        .collect();
    assert_eq!(added, [("add:DELETE /pets/{id}", Some("Pet ops"))]);
    let orphaned: Vec<(String, Id, &str)> = plan
        .orphaned
        .iter()
        .map(|o| (o.key.clone(), o.request, o.operation.as_str()))
        .collect();
    assert_eq!(
        orphaned,
        [(format!("del:{}", s.create), s.create, "POST /pets")]
    );
    assert!(plan.moved.is_empty());
    assert_eq!(plan.unchanged, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_default_commit_keeps_the_name_and_updates_params() {
    let s = scenario_s().await;
    s.commit_default().await;
    let list = s.fx.request(s.list);
    assert_eq!(list.name, "All pets");
    let params = names(&list.params);
    assert!(params.contains(&("limit", "", true)), "{params:?}");
    assert!(params.iter().any(|p| p.0 == "offset" && !p.2), "{params:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_default_commit_keeps_the_user_headers() {
    let s = scenario_s().await;
    s.commit_default().await;
    assert_eq!(
        names(&s.fx.request(s.get).headers),
        [("X-Trace", "1", true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_default_commit_keeps_create_adds_delete_and_moves_base_url() {
    let s = scenario_s().await;
    let (_, report) = s.commit_default().await;
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
    let delete = s.fx.id("Delete pet").await;
    assert!(report.created.contains(&delete));
    let d = s.fx.request(delete);
    assert_eq!(
        (d.method.as_str(), d.url.as_str()),
        ("DELETE", "{{baseUrl}}/pets/:id")
    );
    let folder = s.fx.folder(s.folder);
    assert_eq!(folder.name, "Pet ops");
    assert!(request_ids(&folder.items).contains(&delete));
    assert_eq!(
        base_url(&s.fx, s.collection),
        "https://pets.example.test/v2"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_commit_keeps_examples_ids_order_and_other_variables() {
    let s = scenario_s().await;
    let before = s.fx.collection(s.collection);
    let examples = s.fx.engine.example_list(s.list).await.unwrap();
    let kept = |fx: &Fx| {
        [s.list, s.create, s.get].map(|id| {
            let r = fx.request(id);
            (r.settings, r.assertions)
        })
    };
    let kept_before = kept(&s.fx);
    s.commit_default().await;
    assert_eq!(kept(&s.fx), kept_before);
    let after = s.fx.collection(s.collection);
    let delete = s.fx.id("Delete pet").await;
    assert_eq!(
        request_ids(&after.items),
        [request_ids(&before.items), vec![delete]].concat()
    );
    assert_eq!(s.fx.engine.example_list(s.list).await.unwrap(), examples);
    let token: Vec<&str> = after
        .variables
        .iter()
        .filter(|v| v.key == "token")
        .map(|v| v.value.as_str())
        .collect();
    assert_eq!(token, ["abc"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_h_preview_right_after_commit_has_only_the_orphan_left() {
    let s = scenario_s().await;
    s.commit_default().await;
    let plan = s.preview().await;
    assert!(
        plan.added.is_empty() && plan.updated.is_empty(),
        "{plan:#?}"
    );
    assert!(
        plan.conflicts.is_empty() && plan.moved.is_empty(),
        "{plan:#?}"
    );
    assert_eq!(plan.orphaned.len(), 1);
    assert_eq!(plan.unchanged, 3);
    assert!(!plan.relink);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_i_unchanged_spec_previews_only_unchanged() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    let plan = fx
        .engine
        .spec_sync_preview(PETS, Some(report.collection))
        .await
        .unwrap();
    assert!(all_empty(&plan), "{plan:#?}");
    assert_eq!(plan.unchanged, 3);
    assert!(!plan.relink);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_theirs_headers_takes_the_spec_headers_only() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    s.fx.commit(
        &plan,
        default_include(&plan),
        vec![format!("con:{}:headers", s.get)],
    )
    .await
    .unwrap();
    let headers = s.fx.request(s.get).headers;
    assert!(headers.iter().all(|h| h.key != "X-Trace"), "{headers:?}");
    assert!(
        headers
            .iter()
            .any(|h| h.key == "X-Api-Version" && h.enabled),
        "{headers:?}"
    );
    assert_eq!(s.fx.request(s.list).name, "All pets");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_theirs_name_takes_the_spec_name() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let theirs = vec![
        format!("con:{}:headers", s.get),
        format!("con:{}:name", s.list),
    ];
    s.fx.commit(&plan, default_include(&plan), theirs)
        .await
        .unwrap();
    assert_eq!(s.fx.request(s.list).name, "List all pets");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_included_orphan_goes_to_the_trash_and_comes_back() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let mut include = default_include(&plan);
    include.push(format!("del:{}", s.create));
    let report = s.fx.commit(&plan, include, vec![]).await.unwrap();
    assert_eq!(report.deleted, [s.create]);
    assert!(find_request(&s.fx.model(), s.create).is_none());
    let undo = report.delete_undo.expect("delete_undo");
    s.fx.engine.restore_deleted(undo).await.unwrap();
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_unknown_keys_are_refused_and_nothing_is_written() {
    let s = scenario_s().await;
    let before = s.fx.collection_files();
    for (include, theirs, key) in [
        (vec!["upd:nope".to_string()], vec![], "upd:nope"),
        (vec![], vec!["con:nope:name".to_string()], "con:nope:name"),
    ] {
        let plan = s.preview().await;
        let e = s.fx.commit(&plan, include, theirs).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.sync_unknown_item".into(), args(&[("key", key)]))
        );
        assert_eq!(s.fx.collection_files(), before);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_renamed_path_parameter_is_two_moves_without_url_updates() {
    let s = scenario_s_prime().await;
    let delete = s.fx.id("Delete pet").await;
    let plan = s.preview().await;
    let moved: Vec<(String, Id, &str, &str)> = plan
        .moved
        .iter()
        .map(|m| (m.key.clone(), m.request, m.from.as_str(), m.to.as_str()))
        .collect();
    assert_eq!(
        moved,
        [
            (
                format!("mov:{}", s.get),
                s.get,
                "GET /pets/{id}",
                "GET /pets/{petId}"
            ),
            (
                format!("mov:{delete}"),
                delete,
                "DELETE /pets/{id}",
                "DELETE /pets/{petId}"
            ),
        ]
    );
    assert!(
        plan.added.iter().all(|a| !a.operation.contains("{petId}")),
        "{plan:#?}"
    );
    assert!(
        plan.orphaned
            .iter()
            .all(|o| o.request != s.get && o.request != delete),
        "{plan:#?}"
    );
    for u in &plan.updated {
        if u.request == Some(s.get) || u.request == Some(delete) {
            assert!(!u.groups.contains(&SyncGroup::Url), "{u:?}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_commit_applies_the_move_and_keeps_user_edits() {
    let s = scenario_s_prime().await;
    s.commit_default().await;
    let get = s.fx.request(s.get);
    assert_eq!(get.url, "{{baseUrl}}/pets/:petId");
    assert_eq!(openapi(&get.extra)["operation"], json!("GET /pets/{petId}"));
    assert!(get.headers.iter().any(|h| h.key == "X-Trace"), "{get:?}");
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_added_operation_goes_to_the_linked_folder_after_rename() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    assert_eq!(plan.added[0].folder.as_deref(), Some("Pet ops"));
    s.commit_default().await;
    let delete = s.fx.id("Delete pet").await;
    assert!(request_ids(&s.fx.folder(s.folder).items).contains(&delete));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_new_tag_creates_a_linked_folder() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    let owners = format!(
        "{PETS_V1}  /owners:\n    get:\n      tags: [owners]\n      operationId: listOwners\n      summary: List owners\n      responses:\n        '200':\n          description: OK\n"
    );
    fx.put(PETS, owners.as_bytes());
    let (plan, _) = fx.sync(Some(report.collection)).await;
    assert_eq!(plan.added[0].folder.as_deref(), Some("owners"));
    let coll = fx.collection(report.collection);
    let folder = coll
        .items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == "owners" => Some(f.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder owners: {:?}", coll.items));
    assert_eq!(openapi(&folder.extra), json!({"tag": "owners"}));
    assert_eq!(request_ids(&folder.items).len(), 1);
}

/// `PETS_V1` imported with plain Import (no links).
async fn imported() -> (Fx, Id) {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let batch = fx.engine.import_preview_text(PETS_V1.into()).await.unwrap();
    let include = batch
        .sources
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.key.clone()))
        .collect();
    let vars = fx.vars().await;
    fx.engine
        .import_commit(batch.id, ParentRef::Workspace, include, vars)
        .await
        .unwrap();
    let id = fx.id("Pets API").await;
    (fx, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_plain_import_matches_by_method_and_url() {
    let (fx, coll) = imported().await;
    let plan = fx.engine.spec_sync_preview(PETS, Some(coll)).await.unwrap();
    assert!(all_empty(&plan), "{plan:#?}");
    assert_eq!(plan.unchanged, 3);
    assert!(plan.relink);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_empty_commit_links_everything() {
    let (fx, coll) = imported().await;
    let plan = fx.engine.spec_sync_preview(PETS, Some(coll)).await.unwrap();
    fx.commit(&plan, vec![], vec![]).await.unwrap();
    let c = fx.collection(coll);
    for id in request_ids(&c.items) {
        let link = openapi(&fx.request(id).extra);
        assert!(link["operation"].is_string(), "{link}");
        assert!(link["sync"].is_object(), "{link}");
    }
    let link = openapi(&c.extra);
    assert_eq!(link["spec"], json!(PETS));
    assert!(link["spec_hash"].is_string(), "{link}");
    let again = fx.engine.spec_sync_preview(PETS, Some(coll)).await.unwrap();
    assert!(!again.relink);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_renamed_before_linking_is_a_name_conflict() {
    let (fx, coll) = imported().await;
    let get = fx.id("Get pet").await;
    fx.engine.rename_item(get, "Pet").await.unwrap();
    let plan = fx.engine.spec_sync_preview(PETS, Some(coll)).await.unwrap();
    let keys: Vec<&str> = plan.conflicts.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, [format!("con:{get}:name")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_d_duplicate_link_warns_and_skips_the_second_request() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    let get = fx.id("Get pet").await;
    let copy = Id::new();
    let fx = fx
        .reopen(|ws| {
            let Item::Folder(f) = &mut ws.collections[0].items[0] else {
                panic!("no folder")
            };
            let mut r = f
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Request(r) if r.id == get => Some(r.clone()),
                    _ => None,
                })
                .unwrap();
            r.id = copy;
            r.name = "Get pet again".into();
            f.items.push(Item::Request(r));
        })
        .await;
    fx.put(PETS, PETS_V2.as_bytes());
    let plan = fx
        .engine
        .spec_sync_preview(PETS, Some(report.collection))
        .await
        .unwrap();
    let dup: Vec<_> = plan
        .warnings
        .iter()
        .filter(|w| w.code == "spec.sync_duplicate_link")
        .collect();
    assert_eq!(dup.len(), 1, "{:?}", plan.warnings);
    assert_eq!(dup[0].args, args(&[("operation", "GET /pets/{id}")]));
    assert!(
        plan.updated.iter().all(|u| u.request != Some(copy)),
        "{plan:#?}"
    );
    assert!(
        plan.conflicts.iter().all(|c| c.request != Some(copy)),
        "{plan:#?}"
    );
    assert!(plan.orphaned.iter().all(|o| o.request != copy), "{plan:#?}");
}
