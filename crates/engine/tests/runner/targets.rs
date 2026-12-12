//! What a run sends for each kind of target, and which path names which target.
//!
//! Clause map:
//! - AC-02.a: `Item(Shop)` → `[Get customer, Create order, Stats, Binary]`, target collection
//! - AC-02.b: `Item(Customers)` → `[Get customer]` (folder); `Item(Ping)` → `[Ping]` (request)
//! - AC-02.c: `Workspace` → the 13 ids of the fixture, target workspace named `shop-api`
//! - AC-02.d: `folders = ["admin", "Customers"]` → tree order, not flag order
//! - AC-02.e: `requests = [Binary, Get customer, Binary]` → `[Binary, Get customer]`
//! - AC-02.f: unknown folder → `run.folder_not_found {name}`, nothing sent
//! - AC-02.g: request outside the target → `run.request_not_in_target {id}`; unknown id →
//!   `engine.not_found`; nothing sent
//! - AC-02.h: empty collection → `Ok`, no item, zero totals

use sendrook_model::{Id, RunOptions, RunTarget, RunTargetInfo, RunTargetKind, RunTotals};

use crate::support::data_scope::{find_meta_file, find_req_file};
use crate::support::run::*;

const SHOP: &[&str] = &["Get customer", "Create order", "Stats", "Binary"];

#[tokio::test]
async fn ac02_a_collection_runs_its_requests_in_tree_order() {
    let s = shop().await;
    let shop_id = s.collection("Shop");
    let report = s.report_of(shop_id).await;
    assert_eq!(report.request_ids, s.reqs(SHOP));
    assert_eq!(names(&report), SHOP);
    let paths: Vec<&str> = items(&report).iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "Shop / Customers / Get customer",
            "Shop / Create order",
            "Shop / Admin / Stats",
            "Shop / Admin / Binary",
        ]
    );
    assert_eq!(
        report.target,
        RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: shop_id,
            name: "Shop".into(),
        }
    );
}

#[tokio::test]
async fn ac02_b_folder_and_request_targets() {
    let s = shop().await;
    let customers = s.folder("Customers");
    let report = s.report_of(customers).await;
    assert_eq!(report.request_ids, s.reqs(&["Get customer"]));
    assert_eq!(
        report.target,
        RunTargetInfo {
            kind: RunTargetKind::Folder,
            id: customers,
            name: "Customers".into(),
        }
    );

    let ping = s.req("Ping");
    let report = s.report_of(ping).await;
    assert_eq!(report.request_ids, vec![ping]);
    assert_eq!(names(&report), ["Ping"]);
    assert_eq!(
        report.target,
        RunTargetInfo {
            kind: RunTargetKind::Request,
            id: ping,
            name: "Ping".into(),
        }
    );
}

#[tokio::test]
async fn ac02_c_workspace_runs_every_collection_in_manifest_order() {
    let s = shop().await;
    let report = s.report(RunTarget::Workspace, RunOptions::default()).await;
    let all = [
        "Get customer",
        "Create order",
        "Stats",
        "Binary",
        "Missing",
        "Down",
        "Throws",
        "Late",
        "Ping",
        "Needs prompt",
        "Never",
        "Slow",
        "After",
    ];
    assert_eq!(report.request_ids, s.reqs(&all));
    assert_eq!(
        report.target,
        RunTargetInfo {
            kind: RunTargetKind::Workspace,
            id: s.ws.id,
            name: "shop-api".into(),
        }
    );
}

#[tokio::test]
async fn ac02_d_folders_filter_keeps_tree_order() {
    let s = shop().await;
    let options = RunOptions {
        folders: vec!["  admin ".into(), "Customers".into()],
        ..RunOptions::default()
    };
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    let kept = ["Get customer", "Stats", "Binary"];
    assert_eq!(report.request_ids, s.reqs(&kept));
    assert_eq!(names(&report), kept);
}

#[tokio::test]
async fn ac02_d_folder_name_is_trimmed_and_case_insensitive() {
    let s = shop().await;
    let options = RunOptions {
        folders: vec!["  customers  ".into()],
        ..RunOptions::default()
    };
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    assert_eq!(report.request_ids, s.reqs(&["Get customer"]));
}

#[tokio::test]
async fn ac02_e_requests_keep_caller_order_without_duplicates() {
    let s = shop().await;
    let options = RunOptions {
        requests: Some(s.reqs(&["Binary", "Get customer", "Binary"])),
        ..RunOptions::default()
    };
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), options)
        .await;
    assert_eq!(report.request_ids, s.reqs(&["Binary", "Get customer"]));
    assert_eq!(names(&report), ["Binary", "Get customer"]);
}

#[tokio::test]
async fn ac02_f_unknown_folder_fails_before_sending() {
    let s = shop().await;
    let options = RunOptions {
        folders: vec!["Nope".into()],
        ..RunOptions::default()
    };
    let (code, args) = early_err(s.run(RunTarget::Item(s.collection("Shop")), options).await);
    assert_eq!(code, "run.folder_not_found");
    assert_eq!(args.get("name").map(String::as_str), Some("Nope"));
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac02_g_request_outside_target_or_unknown_id_fails_before_sending() {
    let s = shop().await;
    let ping = s.req("Ping");
    let options = RunOptions {
        requests: Some(vec![s.req("Get customer"), ping]),
        ..RunOptions::default()
    };
    let (code, args) = early_err(s.run(RunTarget::Item(s.collection("Shop")), options).await);
    assert_eq!(code, "run.request_not_in_target");
    assert_eq!(args.get("id"), Some(&ping.to_string()));

    let (code, _) = early_err(
        s.run(RunTarget::Item(Id::new()), RunOptions::default())
            .await,
    );
    assert_eq!(code, "engine.not_found");
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac02_h_empty_collection_runs_nothing() {
    let s = shop().await;
    let report = s.report_of(s.collection("Empty")).await;
    assert!(report.request_ids.is_empty());
    assert_eq!(report.iterations.len(), 1);
    assert!(report.iterations[0].items.is_empty());
    assert_eq!(report.totals, RunTotals::default());
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn open_run_path_names_workspace_collection_folder_and_request() {
    let s = shop().await;
    let root = s.dir.path();
    assert_eq!(s.engine.open_run_path(root).unwrap(), RunTarget::Workspace);

    let shop_dir = find_meta_file(root, "_collection.yaml", "Shop");
    assert_eq!(
        s.engine.open_run_path(shop_dir.parent().unwrap()).unwrap(),
        RunTarget::Item(s.collection("Shop"))
    );
    let admin_dir = find_meta_file(root, "_folder.yaml", "Admin");
    assert_eq!(
        s.engine.open_run_path(admin_dir.parent().unwrap()).unwrap(),
        RunTarget::Item(s.folder("Admin"))
    );
    let ping = find_req_file(root, "Ping").unwrap();
    assert_eq!(
        s.engine.open_run_path(&ping).unwrap(),
        RunTarget::Item(s.req("Ping"))
    );

    let other = s.data.path().join("notes.txt");
    std::fs::write(&other, "x").unwrap();
    let err = s.engine.open_run_path(&other).unwrap_err();
    assert_eq!(err.code(), "run.not_a_target");
}
