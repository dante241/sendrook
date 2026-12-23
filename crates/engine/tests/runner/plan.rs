//! `Engine::run_plan`: what a run of a target would send, without sending, and the
//! target's path on disk.
//!
//! Clause map:
//! - AC-15.a: `run_plan(Workspace).items` = every request in tree order, `path` =
//!   `"<collection> / <folder…> / <request>"` like `RunItem.path`, `method` from the draft
//! - AC-15.b: an empty folder → `items = []`; a request → 1 item; an unknown id →
//!   `engine.not_found`
//! - AC-15.e: `target_path`: workspace `"."`, collection `Shop` `"collections/shop"`, folder
//!   its folder, request its `.req.yaml`, `/`-separated, relative to the workspace root;
//!   `open_run_path(<root>/<target_path>)` opens that same target

use std::path::Path;

use sendrook_model::{
    Id, NewItem, ParentRef, RequestEdit, RunOptions, RunPlan, RunPlanItem, RunTarget,
};

use crate::support::run::*;

async fn plan(s: &Shop, target: RunTarget) -> RunPlan {
    s.engine.run_plan(target).await.expect("run_plan failed")
}

fn names(plan: &RunPlan) -> Vec<&str> {
    plan.items.iter().map(|i| i.name.as_str()).collect()
}

/// `path` relative to the workspace root of `s`, `/`-separated.
fn relative(s: &Shop, path: &Path) -> String {
    let (path, root) = (
        dunce::canonicalize(path).unwrap(),
        dunce::canonicalize(s.dir.path()).unwrap(),
    );
    let rel = path.strip_prefix(&root).expect("outside the workspace");
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

/// `target_path` of `id` is the path given; the run path opens `id` again.
async fn assert_target_path(s: &Shop, id: Id, want: &str) {
    let got = plan(s, RunTarget::Item(id)).await.target_path;
    assert_eq!(got, want);
    assert!(!got.contains('\\'), "{got}");
    let opened = s.engine.open_run_path(&s.dir.path().join(&got));
    assert_eq!(opened.expect("not a run target"), RunTarget::Item(id));
}

#[tokio::test]
async fn ac15_a_workspace_plan_lists_every_request_in_tree_order() {
    let s = shop().await;
    let p = plan(&s, RunTarget::Workspace).await;
    let want = [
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
    assert_eq!(names(&p), want);
    let paths: Vec<&str> = p.items.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths[..4],
        [
            "Shop / Customers / Get customer",
            "Shop / Create order",
            "Shop / Admin / Stats",
            "Shop / Admin / Binary",
        ]
    );
    assert_eq!(paths[12], "Slow / After");
    assert_eq!(p.items[0].id, s.req("Get customer"));
    let methods: Vec<&str> = p.items.iter().map(|i| i.method.as_str()).collect();
    assert_eq!(
        methods,
        [
            "GET", "POST", "GET", "GET", "GET", "GET", "GET", "GET", "GET", "GET", "GET", "GET",
            "GET"
        ]
    );
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac15_a_plan_matches_the_items_of_the_run() {
    let s = shop().await;
    let shop_id = s.collection("Shop");
    let p = plan(&s, RunTarget::Item(shop_id)).await;
    let report = s
        .report(RunTarget::Item(shop_id), RunOptions::default())
        .await;
    let ran: Vec<RunPlanItem> = (items(&report).into_iter())
        .map(|i| RunPlanItem {
            id: i.request_id,
            name: i.name.clone(),
            method: i.method.clone(),
            path: i.path.clone(),
        })
        .collect();
    assert_eq!(p.items, ran);
}

#[tokio::test]
async fn ac15_a_method_comes_from_the_draft() {
    let s = shop().await;
    let binary = s.req("Binary");
    (s.engine)
        .edit_request(binary, RequestEdit::Method("HEAD".into()))
        .await
        .unwrap();
    let p = plan(&s, RunTarget::Item(s.folder("Admin"))).await;
    assert_eq!(names(&p), ["Stats", "Binary"]);
    assert_eq!(p.items[1].method, "HEAD");
}

#[tokio::test]
async fn ac15_b_empty_folder_request_and_unknown_id() {
    let s = shop().await;
    let (folder, _) = (s.engine)
        .create_item(
            ParentRef::Collection(s.collection("Empty")),
            NewItem::Folder,
            "Nothing",
            None,
        )
        .await
        .unwrap();
    assert!(plan(&s, RunTarget::Item(folder)).await.items.is_empty());

    let ping = s.req("Ping");
    let one = plan(&s, RunTarget::Item(ping)).await;
    assert_eq!(names(&one), ["Ping"]);
    assert_eq!(one.items[0].id, ping);
    assert_eq!(one.items[0].path, "Broken / Ping");

    let err = s.engine.run_plan(RunTarget::Item(Id::new())).await;
    assert_eq!(
        err.expect_err("unknown id planned").code(),
        "engine.not_found"
    );
}

#[tokio::test]
async fn ac15_e_collection_folder_and_request_paths_are_on_disk_paths() {
    let s = shop().await;
    assert_target_path(&s, s.collection("Shop"), "collections/shop").await;

    let folder = s.folder("Customers");
    let meta = s.engine.item_file(folder).unwrap();
    let want = relative(&s, meta.parent().unwrap());
    assert!(want.starts_with("collections/shop/"), "{want}");
    assert_target_path(&s, folder, &want).await;

    let request = s.req("Get customer");
    let want = relative(&s, &s.engine.item_file(request).unwrap());
    assert!(want.starts_with("collections/shop/"), "{want}");
    assert!(want.ends_with(".req.yaml"), "{want}");
    assert_target_path(&s, request, &want).await;
}

#[tokio::test]
async fn ac15_e_workspace_path_is_dot() {
    let s = shop().await;
    let p = plan(&s, RunTarget::Workspace).await;
    assert_eq!(p.target_path, ".");
    let opened = s.engine.open_run_path(&s.dir.path().join(&p.target_path));
    assert_eq!(opened.expect("not a run target"), RunTarget::Workspace);
}
