//! Source control status of the open workspace: the changed files with the sidebar
//! node each one belongs to, the marks of those nodes folded up the tree, and the
//! status pushed on `subscribe_git` after every change on disk, save or Git command.
//! Writes under `.git/` only refresh the status, they never reload the workspace.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sendrook_engine::{CreateOptions, Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Example, ExampleBody, ExampleResponse, GitFileState, GitItemMark, GitMark, GitStatus,
    HttpVersion, Id, NewItem, ParentRef, RequestEdit, TreeNode, WorkspaceEvent, WorkspaceTemplate,
    to_yaml,
};
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time::{Instant, sleep, timeout};

use crate::git_support::{G, git, git_env, scenario_c, scenario_g};

/// How long after a change its status (or workspace event) may arrive.
const SOON: Duration = Duration::from_secs(2);
/// How long nothing may arrive when nothing changed.
const QUIET: Duration = Duration::from_millis(2500);

const LIST_ORDERS: &str = "collections/shop/list-orders.req.yaml";
const DELETE_ORDER: &str = "collections/shop/admin/delete-order.req.yaml";
const ADMIN_META: &str = "collections/shop/admin/_folder.yaml";

fn mark(id: Id, mark: GitMark) -> GitItemMark {
    GitItemMark { id, mark }
}

/// `marks` sorted by id, the order `GitStatus.items` has.
fn sorted(mut marks: Vec<GitItemMark>) -> Vec<GitItemMark> {
    marks.sort_by_key(|m| m.id);
    marks
}

fn file<'a>(s: &'a GitStatus, path: &str) -> &'a sendrook_model::GitFile {
    s.files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {:?}", s.files))
}

/// Rewrites the `url:` line of the request file `rel` under `root` to `url`.
fn write_url(root: &Path, rel: &str, url: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    let edited: String = text
        .lines()
        .map(|line| {
            if line.starts_with("url:") {
                format!("url: '{url}'\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    assert_ne!(edited, text, "no url line in {text}");
    std::fs::write(path, edited).unwrap();
}

/// Sets the URL of request `id` through the engine and saves it.
async fn save_url(engine: &Engine, id: Id, url: &str) {
    engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
}

/// The first status on `rx` within [`SOON`] that `ok` accepts.
async fn next_git(
    rx: &mut Receiver<GitStatus>,
    what: &str,
    ok: impl Fn(&GitStatus) -> bool,
) -> GitStatus {
    let end = Instant::now() + SOON;
    let mut seen = vec![];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(s)) if ok(&s) => return s,
            Ok(Ok(s)) => seen.push(s),
            Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("git status channel closed"),
            Err(_) => panic!("no status {what} within {SOON:?}; got {seen:#?}"),
        }
    }
}

/// `git_status()` polled until `ok` accepts it, for at most [`SOON`] (the watcher
/// has to load a file changed on disk first).
async fn status_until(engine: &Engine, what: &str, ok: impl Fn(&GitStatus) -> bool) -> GitStatus {
    let end = Instant::now() + SOON;
    loop {
        let s = engine.git_status().await.unwrap();
        if ok(&s) {
            return s;
        }
        if Instant::now() >= end {
            panic!("no status {what} within {SOON:?}; last {s:#?}");
        }
        sleep(Duration::from_millis(100)).await;
    }
}

/// Asserts nothing arrives on `rx` for [`QUIET`].
async fn assert_quiet<T: Clone + std::fmt::Debug>(rx: &mut Receiver<T>, what: &str) {
    if let Ok(got) = timeout(QUIET, rx.recv()).await {
        panic!("{what}: unexpected {got:#?}");
    }
}

/// Drops whatever `rx` receives until it stays silent for a second (events of the
/// scenario setup still in flight).
async fn settle<T: Clone>(rx: &mut Receiver<T>) {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if timeout(Duration::from_secs(1), rx.recv()).await.is_err() {
            return;
        }
    }
    panic!("events never stopped");
}

fn find<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            find(&n.children, name)
        }
    })
}

/// Saves example `ok` of `List orders` by writing its files under `w`, as a
/// teammate's pull would.
fn write_example(w: &Path, list_orders: Id) -> String {
    let yaml = "collections/shop/list-orders.ok.example.yaml";
    let body = "collections/shop/list-orders.ok.example.body";
    std::fs::write(w.join(body), "[]").unwrap();
    let example = Example {
        id: Id::new(),
        request_id: list_orders,
        name: "ok".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![],
            body: ExampleBody::File { path: body.into() },
            extra: Default::default(),
        },
        extra: Default::default(),
    };
    std::fs::write(w.join(yaml), to_yaml(&example).unwrap()).unwrap();
    yaml.into()
}

// AC-09.a: a pull that leaves conflict markers in `create-order.req.yaml` reloads
// the workspace with the ours side.
#[tokio::test]
async fn ac09_a_pull_with_markers_reloads_with_the_ours_side() {
    let g = scenario_g().await;
    let mut ws = g.engine.subscribe();
    scenario_c(&g).await;
    let text = std::fs::read_to_string(g.w.join(G::CREATE_ORDER)).unwrap();
    assert!(text.contains("<<<<<<<"), "no markers in {text}");

    let event: WorkspaceEvent = {
        let end = Instant::now() + SOON;
        let mut last = None;
        while let Ok(got) = timeout(end.saturating_duration_since(Instant::now()), ws.recv()).await
        {
            match got {
                Ok(e) => last = Some(e),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
        last.expect("no WorkspaceEvent after the pull")
    };
    let node = find(&event.tree.nodes, "Create order").expect("Create order left the tree");
    assert_eq!(node.id, g.create_order);
    let draft = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/v2/orders");
}

// AC-09.b: opening the workspace again warns about the conflicted file.
#[tokio::test]
async fn ac09_b_reopen_warns_git_conflict_with_the_path() {
    let g = scenario_g().await;
    scenario_c(&g).await;

    let snap = g.engine.open_workspace(&g.w).await.unwrap();
    assert!(
        snap.warnings
            .iter()
            .any(|d| d.code == "workspace.git_conflict"
                && d.args.get("path").map(String::as_str) == Some(G::CREATE_ORDER)),
        "{:#?}",
        snap.warnings
    );
    assert!(find(&snap.tree.nodes, "Create order").is_some());
}

// AC-09.c: a write only under `.git/` sends no `WorkspaceEvent`.
#[tokio::test]
async fn ac09_c_git_dir_writes_send_no_workspace_event() {
    let g = scenario_g().await;
    let mut ws = g.engine.subscribe();
    settle(&mut ws).await;

    git(&g.w, &["commit", "-q", "--allow-empty", "-m", "x"]);
    assert_quiet(&mut ws, "commit --allow-empty").await;
}

// AC-10.a: a saved edit of `Create order` marks it and its collection modified.
#[tokio::test]
async fn ac10_a_saved_edit_marks_request_and_collection_modified() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(s.files.len(), 1, "{:#?}", s.files);
    assert_eq!(s.files[0].path, G::CREATE_ORDER);
    assert_eq!(s.files[0].item, Some(g.create_order));
    assert_eq!(
        s.items,
        sorted(vec![
            mark(g.create_order, GitMark::Modified),
            mark(g.shop, GitMark::Modified),
        ])
    );
}

// AC-10.b: a new request in `Admin` is `new`, `Admin` and `Shop` fold to `modified`.
#[tokio::test]
async fn ac10_b_new_request_in_folder_marks_new_and_folds_up_two_levels() {
    let g = scenario_g().await;
    let (refund, _) = g
        .engine
        .create_item(ParentRef::Folder(g.admin), NewItem::Request, "Refund", None)
        .await
        .unwrap();
    g.engine.save_request(refund).await.unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(file(&s, ADMIN_META).item, Some(g.admin));
    let new = s
        .files
        .iter()
        .find(|f| f.item == Some(refund))
        .unwrap_or_else(|| panic!("no file of Refund in {:#?}", s.files));
    assert_eq!(new.state, GitFileState::New);
    assert_eq!(
        s.items,
        sorted(vec![
            mark(refund, GitMark::New),
            mark(g.admin, GitMark::Modified),
            mark(g.shop, GitMark::Modified),
        ])
    );
}

// AC-10.b: a new example of `List orders` marks `List orders` modified; the example
// file belongs to its request.
#[tokio::test]
async fn ac10_b_new_example_marks_its_request_modified() {
    let g = scenario_g().await;
    let yaml = write_example(&g.w, g.list_orders);

    let s = status_until(&g.engine, "with the example of List orders", |s| {
        s.files
            .iter()
            .any(|f| f.path == yaml && f.item == Some(g.list_orders))
    })
    .await;
    assert!(
        s.items.contains(&mark(g.list_orders, GitMark::Modified)),
        "{:#?}",
        s.items
    );
    assert!(
        s.items.windows(2).all(|p| p[0].id < p[1].id),
        "{:#?}",
        s.items
    );
}

// AC-10.c: a staged change is marked like an unstaged one.
#[tokio::test]
async fn ac10_c_staged_change_is_still_marked() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    git(&g.w, &["add", "-A"]);

    let s = g.engine.git_status().await.unwrap();
    let f = file(&s, G::CREATE_ORDER);
    assert!(f.staged);
    assert_eq!(f.item, Some(g.create_order));
    assert_eq!(
        s.items,
        sorted(vec![
            mark(g.create_order, GitMark::Modified),
            mark(g.shop, GitMark::Modified),
        ])
    );
}

// AC-10.c: a conflicted file is `conflicted`; a folder folds `conflicted` over
// `modified` over `new`.
#[tokio::test]
async fn ac10_c_conflicted_wins_over_modified_over_new() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v2/orders").await;
    let (refund, _) = g
        .engine
        .create_item(ParentRef::Folder(g.admin), NewItem::Request, "Refund", None)
        .await
        .unwrap();
    g.engine.save_request(refund).await.unwrap();

    let s = g.engine.git_status().await.unwrap();
    let f = file(&s, G::CREATE_ORDER);
    assert_eq!(f.state, GitFileState::Conflicted);
    assert_eq!(f.item, Some(g.create_order));
    assert_eq!(
        s.items,
        sorted(vec![
            mark(g.create_order, GitMark::Conflicted),
            mark(g.list_orders, GitMark::Modified),
            mark(refund, GitMark::New),
            mark(g.admin, GitMark::Modified),
            mark(g.shop, GitMark::Conflicted),
        ])
    );
}

// AC-10.d: environment, manifest and `specs/` files are listed without an item and
// mark nothing.
#[tokio::test]
async fn ac10_d_environment_manifest_and_specs_have_no_item() {
    let g = scenario_g().await;
    let revision = g.engine.environments().await.unwrap().revision;
    g.engine
        .create_environment("Staging".into(), revision)
        .await
        .unwrap();
    let manifest = g.w.join("sendrook.yaml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text.push_str("# shared settings\n");
    std::fs::write(&manifest, text).unwrap();
    std::fs::create_dir_all(g.w.join("specs")).unwrap();
    std::fs::write(
        g.w.join("specs/orders.yaml"),
        "openapi: 3.0.3\ninfo:\n  title: Orders\n  version: '1'\npaths: {}\n",
    )
    .unwrap();

    let s = status_until(&g.engine, "with manifest, spec and environment", |s| {
        let has = |p: &dyn Fn(&str) -> bool| s.files.iter().any(|f| p(&f.path));
        has(&|p| p == "sendrook.yaml")
            && has(&|p| p == "specs/orders.yaml")
            && has(&|p| p.starts_with("environments/") && p.ends_with(".env.yaml"))
    })
    .await;
    assert!(s.files.iter().all(|f| f.item.is_none()), "{:#?}", s.files);
    assert_eq!(s.items, vec![]);
}

// AC-10.e: once everything is committed, no files and no marks.
#[tokio::test]
async fn ac10_e_after_committing_everything_files_and_items_are_empty() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    git(&g.w, &["add", "-A"]);
    git(&g.w, &["commit", "-q", "-m", "feat: v2"]);

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(s.files, vec![]);
    assert_eq!(s.items, vec![]);
}

// AC-10.f: a workspace outside any repository has no repo, files or marks, and is
// not an error.
#[tokio::test]
async fn ac10_f_workspace_without_repository_is_ok_with_no_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let w = dunce::canonicalize(tmp.path()).unwrap().join("w");
    let shared = EngineShared::new(SharedOptions {
        git_env: git_env(),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
    engine
        .create_workspace_with(
            &w,
            "Shop",
            WorkspaceTemplate::Empty,
            CreateOptions {
                git: false,
                gitignore: true,
            },
        )
        .await
        .unwrap();

    let s = engine.git_status().await.unwrap();
    assert!(s.available);
    assert_eq!(s.repo, None);
    assert_eq!(s.files, vec![]);
    assert_eq!(s.items, vec![]);
}

// AC-10.f: a missing `git_program` makes `available` false while the repository is
// still read.
#[tokio::test]
async fn ac10_f_missing_program_is_unavailable_but_repo_is_read() {
    let G {
        tmp,
        engine,
        w,
        create_order,
        shop,
        ..
    } = scenario_g().await;
    drop(engine);
    let missing: PathBuf = tmp.path().join("no-such-git");
    let shared = EngineShared::new(SharedOptions {
        git_program: Some(missing),
        git_env: git_env(),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
    engine.open_workspace(&w).await.unwrap();
    save_url(&engine, create_order, "{{baseUrl}}/v2/orders").await;

    let s = engine.git_status().await.unwrap();
    assert!(!s.available);
    let repo = s.repo.as_ref().expect("repo read without the git program");
    assert_eq!(repo.branch.as_deref(), Some("main"));
    assert_eq!(file(&s, G::CREATE_ORDER).item, Some(create_order));
    assert_eq!(
        s.items,
        sorted(vec![
            mark(create_order, GitMark::Modified),
            mark(shop, GitMark::Modified),
        ])
    );
}

// AC-10.g: a renamed request is marked modified.
#[tokio::test]
async fn ac10_g_renamed_request_is_marked_modified() {
    let g = scenario_g().await;
    let to = "collections/shop/admin/remove-order.req.yaml";
    git(&g.w, &["mv", DELETE_ORDER, to]);

    let s = status_until(&g.engine, "with Delete order renamed", |s| {
        s.files
            .iter()
            .any(|f| f.path == to && f.item == Some(g.delete_order))
    })
    .await;
    let f = file(&s, to);
    assert_eq!(f.state, GitFileState::Renamed);
    assert_eq!(f.from.as_deref(), Some(DELETE_ORDER));
    assert_eq!(
        s.items,
        sorted(vec![
            mark(g.delete_order, GitMark::Modified),
            mark(g.admin, GitMark::Modified),
            mark(g.shop, GitMark::Modified),
        ])
    );
}

// AC-10.g: a deleted request gets no mark, its folder and collection fold to
// `modified`.
#[tokio::test]
async fn ac10_g_deleted_request_marks_only_its_parents() {
    let g = scenario_g().await;
    std::fs::remove_file(g.w.join(DELETE_ORDER)).unwrap();

    let s = status_until(&g.engine, "with Delete order deleted and unloaded", |s| {
        s.files
            .iter()
            .any(|f| f.path == DELETE_ORDER && f.item.is_none())
    })
    .await;
    assert_eq!(file(&s, DELETE_ORDER).state, GitFileState::Deleted);
    assert!(
        !s.items.iter().any(|m| m.id == g.delete_order),
        "{:#?}",
        s.items
    );
    assert!(
        s.items.contains(&mark(g.admin, GitMark::Modified)),
        "{:#?}",
        s.items
    );
    assert!(
        s.items.contains(&mark(g.shop, GitMark::Modified)),
        "{:#?}",
        s.items
    );
    assert!(
        s.items.windows(2).all(|p| p[0].id < p[1].id),
        "{:#?}",
        s.items
    );
}

// AC-11.a: a file written outside the app is pushed within 2 s.
#[tokio::test]
async fn ac11_a_external_write_pushes_status() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    write_url(&g.w, G::CREATE_ORDER, "{{baseUrl}}/v2/orders");

    let s = next_git(&mut rx, "with create-order", |s| {
        s.files.iter().any(|f| f.path == G::CREATE_ORDER)
    })
    .await;
    assert!(s.items.contains(&mark(g.create_order, GitMark::Modified)));
}

// AC-11.b: `save_request` pushes the new status within 2 s.
#[tokio::test]
async fn ac11_b_save_request_pushes_status() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v2/orders").await;

    let s = next_git(&mut rx, "with list-orders", |s| {
        s.files.iter().any(|f| f.path == LIST_ORDERS)
    })
    .await;
    assert_eq!(file(&s, LIST_ORDERS).item, Some(g.list_orders));
}

// AC-11.d: `git commit -am` outside the app (only `.git/` changes) pushes `files []`.
#[tokio::test]
async fn ac11_d_external_commit_pushes_empty_files() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    next_git(&mut rx, "with create-order", |s| {
        s.files.iter().any(|f| f.path == G::CREATE_ORDER)
    })
    .await;

    git(&g.w, &["commit", "-q", "-am", "feat: v2"]);
    let s = next_git(&mut rx, "with no files after the external commit", |s| {
        s.files.is_empty()
    })
    .await;
    assert_eq!(s.items, vec![]);
}

// AC-11.e: an unchanged status (`git status` outside the app) is not pushed.
#[tokio::test]
async fn ac11_e_unchanged_status_is_not_pushed() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    write_url(&g.w, G::CREATE_ORDER, "{{baseUrl}}/v2/orders");
    next_git(&mut rx, "with create-order", |s| {
        s.files.iter().any(|f| f.path == G::CREATE_ORDER)
    })
    .await;
    settle(&mut rx).await;

    git(&g.w, &["status"]);
    assert_quiet(&mut rx, "git status").await;
}
