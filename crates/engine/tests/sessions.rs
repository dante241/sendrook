//! `WorkspaceRegistry`: one engine session per canonical workspace root, every
//! engine over the registry's one `EngineShared` (runtime, console, user settings).

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{Engine, EngineShared, SharedOptions, WorkspaceRegistry};
use sendrook_model::{Id, NewItem, ParentRef, RequestEdit, WorkspaceEvent};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::time::{Instant, sleep, timeout};

fn registry() -> (WorkspaceRegistry, Arc<EngineShared>) {
    let shared =
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap();
    (WorkspaceRegistry::new(shared.clone()), shared)
}

/// A saved workspace at `root` with one request; returns the request id.
/// Written by a throwaway engine so later opens load it from disk.
async fn workspace_at(root: &Path) -> Id {
    let setup = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    setup
        .create_workspace(root, "ws", sendrook_model::WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (coll, _) = setup
        .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
        .await
        .unwrap();
    let (req, _) = setup
        .create_item(ParentRef::Collection(coll), NewItem::Request, "login", None)
        .await
        .unwrap();
    setup
        .edit_request(req, RequestEdit::Url("http://a.example/".into()))
        .await
        .unwrap();
    setup.save_request(req).await.unwrap();
    req
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The request file of `id` in `engine`'s workspace.
fn request_file(engine: &Engine, id: Id) -> std::path::PathBuf {
    engine.item_file(id).unwrap()
}

/// Rewrites `path` as another process would.
fn touch_externally(path: &Path) {
    let text = fs::read_to_string(path).unwrap();
    fs::write(path, format!("{text}x-touched: 1\n")).unwrap();
}

/// Every event received until `deadline`.
async fn events_until(rx: &mut Receiver<WorkspaceEvent>, deadline: Instant) -> usize {
    let mut n = 0;
    while let Ok(Ok(_)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        n += 1;
    }
    n
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac25_a_same_root_through_a_symlink_is_the_same_engine() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    workspace_at(&root).await;
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&root, &link).unwrap();

    let (reg, _) = registry();
    let a = reg.open(&root).await.unwrap().0;
    let b = reg.open(&link).await.unwrap().0;
    assert!(Arc::ptr_eq(&a, &b));
    let c = reg.open(&root.join("..").join("ws")).await.unwrap().0;
    assert!(Arc::ptr_eq(&a, &c));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_b_two_roots_with_the_same_ids_are_independent_engines() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    let id = workspace_at(&one).await;
    copy_dir(&one, &two);

    let (reg, _) = registry();
    let a = reg.open(&one).await.unwrap().0;
    let b = reg.open(&two).await.unwrap().0;
    assert!(!Arc::ptr_eq(&a, &b));

    a.edit_request(id, RequestEdit::Url("http://changed.example/".into()))
        .await
        .unwrap();
    assert_eq!(
        a.request(id).await.unwrap().request.url,
        "http://changed.example/"
    );
    let in_b = b.request(id).await.unwrap();
    assert_eq!(in_b.request.url, "http://a.example/");
    assert!(!in_b.dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_c_concurrent_opens_of_one_root_share_one_engine_and_one_watcher() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    let id = workspace_at(&root).await;

    let (reg, _) = registry();
    let reg = Arc::new(reg);
    let (r1, r2) = (reg.clone(), reg.clone());
    let (p1, p2) = (root.clone(), root.clone());
    let (a, b) = tokio::join!(
        tokio::spawn(async move { r1.open(&p1).await }),
        tokio::spawn(async move { r2.open(&p2).await })
    );
    let (a, b) = (a.unwrap().unwrap().0, b.unwrap().unwrap().0);
    assert!(Arc::ptr_eq(&a, &b));

    // One session watching the root: one external change is reported once.
    let mut rx = a.subscribe();
    sleep(Duration::from_millis(300)).await;
    touch_externally(&request_file(&a, id));
    let n = events_until(&mut rx, Instant::now() + Duration::from_millis(2500)).await;
    assert_eq!(n, 1, "one watcher, one event per change");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_d_failed_open_is_an_error_and_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (good, bad) = (dir.path().join("good"), dir.path().join("bad"));
    let id = workspace_at(&good).await;

    let (reg, _) = registry();
    let kept = reg.open(&good).await.unwrap().0;

    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("sendrook.yaml"), "format_version: [not yaml").unwrap();
    assert!(reg.open(&bad).await.is_err());

    // Fixed on disk: the next open loads it.
    fs::remove_file(bad.join("sendrook.yaml")).unwrap();
    copy_dir(&good, &bad);
    let fixed = reg.open(&bad).await.unwrap().0;
    assert!(!Arc::ptr_eq(&fixed, &kept));
    assert_eq!(
        fixed.request(id).await.unwrap().request.url,
        "http://a.example/"
    );

    // The other engine is untouched.
    assert!(Arc::ptr_eq(&reg.open(&good).await.unwrap().0, &kept));
    assert_eq!(
        kept.request(id).await.unwrap().request.url,
        "http://a.example/"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_e_every_engine_of_a_registry_shares_one_engine_shared() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    workspace_at(&one).await;
    workspace_at(&two).await;

    let (reg, shared) = registry();
    let a = reg.open(&one).await.unwrap().0;
    let b = reg.open(&two).await.unwrap().0;
    let c = reg
        .create(
            &dir.path().join("three"),
            "three",
            sendrook_model::WorkspaceTemplate::Empty,
            sendrook_engine::CreateOptions::default(),
        )
        .await
        .unwrap()
        .0;
    assert!(!Arc::ptr_eq(&a, &b));
    assert!(Arc::ptr_eq(a.shared(), b.shared()));
    assert!(Arc::ptr_eq(a.shared(), c.shared()));
    assert!(Arc::ptr_eq(a.shared(), &shared));

    // One user settings: a change through A is seen through B.
    let before = b.user_settings_snapshot();
    let mut s = before.settings.clone();
    s.editor_font_size += 1;
    a.set_user_settings_checked(s.clone(), before.revision)
        .unwrap();
    assert_eq!(b.user_settings_snapshot().settings, s);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_e_created_workspace_is_the_engine_open_returns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("new");
    let (reg, _) = registry();
    let created = reg
        .create(
            &root,
            "new",
            sendrook_model::WorkspaceTemplate::Empty,
            sendrook_engine::CreateOptions::default(),
        )
        .await
        .unwrap()
        .0;
    assert!(Arc::ptr_eq(&reg.open(&root).await.unwrap().0, &created));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac25_f_dropping_every_handle_ends_the_session_and_its_watcher() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    workspace_at(&root).await;

    let (reg, _) = registry();
    let first = reg.open(&root).await.unwrap().0;
    let again = reg.open(&root).await.unwrap().0;
    let mut rx = first.subscribe();
    let weak = Arc::downgrade(&first);
    drop((first, again));

    assert!(
        weak.upgrade().is_none(),
        "registry must not keep the engine"
    );
    let mut closed = false;
    for _ in 0..250 {
        if let Err(TryRecvError::Closed) = rx.try_recv() {
            closed = true;
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert!(closed, "old engine and its watcher stopped");

    let second = reg.open(&root).await.unwrap().0;
    assert!(weak.upgrade().is_none());
    assert_eq!(Arc::strong_count(&second), 1);
    assert!(second.tree().await.is_ok());
}

#[test]
fn ac25_g_cli_engines_each_have_their_own_shared_state() {
    let a = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let b = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    assert!(!Arc::ptr_eq(a.shared(), b.shared()));
}
