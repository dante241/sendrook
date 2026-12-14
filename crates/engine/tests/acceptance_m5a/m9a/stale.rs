//! AC-21.a–d, AC-04.j: `spec_list` shows the collections linked to each spec and whether
//! the spec changed since their sync; renaming a spec follows the links.

use std::fs;

use sendrook_model::SpecLink;
use serde_json::json;

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac21_a_right_after_sync_the_link_is_fresh() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    assert_eq!(
        fx.entry(PETS).await.collections,
        [SpecLink {
            collection: report.collection,
            name: "Pets API".into(),
            stale: false,
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_comment_makes_it_stale_and_an_empty_commit_relinks() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    fx.put(PETS, format!("{PETS_V1}# a comment\n").as_bytes());
    assert!(fx.entry(PETS).await.collections[0].stale);
    let plan = fx
        .engine
        .spec_sync_preview(PETS, Some(report.collection))
        .await
        .unwrap();
    assert!(
        plan.added.is_empty() && plan.updated.is_empty(),
        "{plan:#?}"
    );
    assert!(
        plan.conflicts.is_empty() && plan.moved.is_empty(),
        "{plan:#?}"
    );
    assert!(plan.orphaned.is_empty(), "{plan:#?}");
    assert!(plan.relink);
    fx.commit(&plan, vec![], vec![]).await.unwrap();
    assert!(!fx.entry(PETS).await.collections[0].stale);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_c_two_linked_collections_are_two_links() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let first = fx.generate().await;
    let second = fx.generate().await;
    let ids: Vec<_> = fx
        .entry(PETS)
        .await
        .collections
        .iter()
        .map(|l| l.collection)
        .collect();
    assert_eq!(ids, [first.collection, second.collection]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_deleted_spec_shows_no_link_and_preview_is_not_found() {
    let fx = fx(&[(PETS, PETS_V1), (USERS, USERS_SPEC)]).await;
    let report = fx.generate().await;
    fs::remove_file(fx.path(PETS)).unwrap();
    let list = fx.engine.spec_list().await.unwrap();
    assert!(
        list.iter().all(|e| e
            .collections
            .iter()
            .all(|l| l.collection != report.collection)),
        "{list:?}"
    );
    let e = fx
        .engine
        .spec_sync_preview(PETS, Some(report.collection))
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "spec.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_j_rename_follows_the_collection_links() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    let path = fx.engine.spec_rename(PETS, "Animals").await.unwrap();
    assert_eq!(path, "specs/animals.yaml");
    assert_eq!(
        openapi(&fx.collection(report.collection).extra)["spec"],
        json!("specs/animals.yaml")
    );
    assert_eq!(
        fx.entry("specs/animals.yaml").await.collections,
        [SpecLink {
            collection: report.collection,
            name: "Pets API".into(),
            stale: false,
        }]
    );
    let plan = fx
        .engine
        .spec_sync_preview("specs/animals.yaml", Some(report.collection))
        .await
        .unwrap();
    assert_eq!(plan.unchanged, 3);
    assert!(!plan.relink);
}
