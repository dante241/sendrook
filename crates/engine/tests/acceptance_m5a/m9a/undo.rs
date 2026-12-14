//! AC-20.a–f: `spec_sync_undo` of a commit (scenario S) and of a generate, stale
//! requests skipped, one `WorkspaceEvent` per commit and per undo, deletions undone too.

use sendrook_model::{RequestEdit, WorkspaceEvent};

use super::support::*;

fn base_url(s: &S) -> String {
    s.fx.collection(s.collection)
        .variables
        .iter()
        .find(|v| v.key == "baseUrl")
        .map(|v| v.value.clone())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_undo_restores_v1_params_base_url_and_trashes_delete() {
    let s = scenario_s().await;
    let (_, report) = s.commit_default().await;
    let delete = s.fx.id("Delete pet").await;
    let undone = s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert_eq!(undone.warnings, vec![]);
    let params: Vec<(String, bool)> =
        s.fx.request(s.list)
            .params
            .iter()
            .map(|p| (p.key.clone(), p.enabled))
            .collect();
    assert_eq!(params, [("limit".to_string(), false)]);
    assert_eq!(base_url(&s), "https://pets.example.test/v1");
    assert!(find_request(&s.fx.model(), delete).is_none());
    let token = s.fx.collection(s.collection).variables;
    assert!(
        token.iter().any(|v| v.key == "token" && v.value == "abc"),
        "{token:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_request_edited_after_sync_is_skipped_with_a_warning() {
    let s = scenario_s().await;
    let (_, report) = s.commit_default().await;
    let url = "https://mine.example.test/pets";
    s.fx.engine
        .edit_request(s.list, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    s.fx.engine.save_request(s.list).await.unwrap();
    let undone = s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    let stale: Vec<_> = undone
        .warnings
        .iter()
        .filter(|w| w.code == "spec.sync_undo_stale")
        .collect();
    assert_eq!(stale.len(), 1, "{:?}", undone.warnings);
    assert_eq!(stale[0].args, args(&[("name", "All pets")]));
    assert_eq!(s.fx.request(s.list).url, url);
    assert_eq!(base_url(&s), "https://pets.example.test/v1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_undo_of_a_generate_trashes_the_collection() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert!(
        fx.model()
            .collections
            .iter()
            .all(|c| c.id != report.collection),
        "collection still there"
    );
    assert!(node(&fx.tree().await.nodes, "Pets API").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_second_undo_of_the_same_id_is_expired() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let report = fx.generate().await;
    fx.engine.spec_sync_undo(report.undo).await.unwrap();
    let e = fx.engine.spec_sync_undo(report.undo).await.unwrap_err();
    assert_eq!(err(e).0, "engine.undo_expired");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_e_commit_and_undo_each_publish_one_workspace_event() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let mut rx = s.fx.engine.subscribe();
    let report =
        s.fx.commit(&plan, default_include(&plan), vec![])
            .await
            .unwrap();
    let delete = report.created[0];
    let events: Vec<WorkspaceEvent> = collect(&mut rx, QUIET).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    assert!(events[0].changed.contains(&s.list), "{:?}", events[0]);
    assert!(events[0].changed.contains(&delete), "{:?}", events[0]);
    let mut rx = s.fx.engine.subscribe();
    s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    let events: Vec<WorkspaceEvent> = collect(&mut rx, QUIET).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    let e = &events[0];
    assert!(
        e.changed.contains(&delete) || e.removed.contains(&delete),
        "{e:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_f_undo_brings_deleted_requests_back_and_expires_their_restore() {
    let s = scenario_s().await;
    let plan = s.preview().await;
    let mut include = default_include(&plan);
    include.push(format!("del:{}", s.create));
    let report = s.fx.commit(&plan, include, vec![]).await.unwrap();
    let delete_undo = report.delete_undo.expect("delete_undo");
    s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
    assert_eq!(base_url(&s), "https://pets.example.test/v1");
    let e = s.fx.engine.restore_deleted(delete_undo).await.unwrap_err();
    assert_eq!(err(e).0, "engine.undo_expired");
}
