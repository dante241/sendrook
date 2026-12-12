//! Which requests a run sends, in which order (AC-02.a–h).

use sendrook_model::{Id, RunOptions, RunTarget, RunTargetInfo, RunTargetKind, RunTotals};

use super::support::*;

fn item_ids(report: &sendrook_model::RunReport) -> Vec<Id> {
    all_items(report).iter().map(|i| i.request_id).collect()
}

#[tokio::test]
async fn ac02_a_collection_runs_in_tree_order() {
    let s = shop().await;
    let ids = s.ids;
    let report = s.report(item(ids.shop), RunOptions::default()).await;
    let want = vec![ids.get_customer, ids.create_order, ids.stats, ids.binary];
    assert_eq!(report.request_ids, want);
    assert_eq!(item_ids(&report), want);
    assert_eq!(
        report.target,
        RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: ids.shop,
            name: "Shop".into(),
        }
    );
}

#[tokio::test]
async fn ac02_b_folder_and_request_targets() {
    let s = shop().await;
    let ids = s.ids;
    let report = s.report(item(ids.customers), RunOptions::default()).await;
    assert_eq!(report.request_ids, [ids.get_customer]);
    assert_eq!(report.target.kind, RunTargetKind::Folder);
    let report = s.report(item(ids.ping), RunOptions::default()).await;
    assert_eq!(report.request_ids, [ids.ping]);
    assert_eq!(report.target.kind, RunTargetKind::Request);
}

#[tokio::test]
async fn ac02_c_workspace_runs_every_collection_in_order() {
    let s = shop().await;
    let i = s.ids;
    let report = s.report(RunTarget::Workspace, RunOptions::default()).await;
    assert_eq!(
        report.request_ids,
        [
            i.get_customer,
            i.create_order,
            i.stats,
            i.binary,
            i.missing,
            i.down,
            i.throws,
            i.late,
            i.ping,
            i.needs_prompt,
            i.never,
            i.slow,
            i.after
        ]
    );
    assert_eq!(report.target.kind, RunTargetKind::Workspace);
    assert_eq!(report.target.name, "shop-api");
}

#[tokio::test]
async fn ac02_d_folders_filter_keeps_tree_order() {
    let s = shop().await;
    let ids = s.ids;
    let options = RunOptions {
        folders: vec!["admin".into(), "Customers".into()],
        ..RunOptions::default()
    };
    let report = s.report(item(ids.shop), options).await;
    assert_eq!(
        report.request_ids,
        [ids.get_customer, ids.stats, ids.binary]
    );
}

#[tokio::test]
async fn ac02_e_requests_keep_caller_order_without_duplicates() {
    let s = shop().await;
    let ids = s.ids;
    let options = RunOptions {
        requests: Some(vec![ids.binary, ids.get_customer, ids.binary]),
        ..RunOptions::default()
    };
    let report = s.report(item(ids.shop), options).await;
    assert_eq!(report.request_ids, [ids.binary, ids.get_customer]);
    assert_eq!(item_ids(&report), [ids.binary, ids.get_customer]);
}

#[tokio::test]
async fn ac02_f_unknown_folder_is_an_error_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        folders: vec!["Nope".into()],
        ..RunOptions::default()
    };
    let e = err_of(s.run(item(s.ids.shop), options).await);
    assert_eq!(e.code(), "run.folder_not_found");
    assert_eq!(e.args().get("name").map(String::as_str), Some("Nope"));
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac02_g_request_outside_target_or_unknown_id_is_an_error() {
    let s = shop().await;
    let options = RunOptions {
        requests: Some(vec![s.ids.ping]),
        ..RunOptions::default()
    };
    let e = err_of(s.run(item(s.ids.shop), options).await);
    assert_eq!(e.code(), "run.request_not_in_target");
    assert_eq!(e.args().get("id").cloned(), Some(s.ids.ping.to_string()));
    let e = err_of(s.run(item(Id::new()), RunOptions::default()).await);
    assert_eq!(e.code(), "engine.not_found");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac02_h_empty_collection_runs_nothing() {
    let s = shop().await;
    let report = s.report(item(s.ids.empty), RunOptions::default()).await;
    assert!(report.request_ids.is_empty());
    assert!(report.iterations[0].items.is_empty());
    assert_eq!(
        report.totals,
        RunTotals {
            requests: 0,
            passed: 0,
            failed: 0,
            errors: 0,
            skipped: 0,
            tests: 0,
            tests_passed: 0,
            tests_failed: 0,
        }
    );
    assert_eq!(s.server.count(), 0);
}
