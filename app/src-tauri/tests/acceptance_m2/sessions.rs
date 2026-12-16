//! One engine session per canonical workspace root, all sharing one runtime,
//! console and user settings (`WorkspaceRegistry` over `EngineShared`).

use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{Engine, EngineShared, SharedOptions, WorkspaceRegistry};
use sendrook_model::{Id, NewItem, ParentRef, RequestEdit};
use tokio::sync::broadcast::error::TryRecvError;

fn registry() -> WorkspaceRegistry {
    WorkspaceRegistry::new(
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap(),
    )
}

/// A workspace on disk with one request; returns (dir, request id).
async fn on_disk(reg: &WorkspaceRegistry) -> (tempfile::TempDir, Id) {
    let dir = tempfile::tempdir().unwrap();
    let e = reg
        .create(
            dir.path(),
            "Registry",
            sendrook_model::WorkspaceTemplate::Empty,
            sendrook_engine::CreateOptions::default(),
        )
        .await
        .unwrap()
        .0;
    let (coll, _) = e
        .create_item(ParentRef::Workspace, NewItem::Collection, "C", None)
        .await
        .unwrap();
    let (req, _) = e
        .create_item(ParentRef::Collection(coll), NewItem::Request, "R", None)
        .await
        .unwrap();
    e.edit_request(req, RequestEdit::Url("http://a.example/".into()))
        .await
        .unwrap();
    e.save_request(req).await.unwrap();
    (dir, req)
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_root_through_a_symlink_shares_one_engine() {
    let reg = registry();
    let (dir, _) = on_disk(&reg).await;
    let a = reg.open(dir.path()).await.unwrap().0;
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("ws");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(dir.path(), &link).unwrap();
    let b = reg.open(&link).await.unwrap().0;
    assert!(Arc::ptr_eq(&a, &b));
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_of_a_workspace_get_separate_engines_and_drafts() {
    let reg = registry();
    let (dir, req) = on_disk(&reg).await;
    let copy = tempfile::tempdir().unwrap();
    copy_dir(dir.path(), copy.path());
    let a = reg.open(dir.path()).await.unwrap().0;
    let b = reg.open(copy.path()).await.unwrap().0;
    assert!(!Arc::ptr_eq(&a, &b));
    a.edit_request(req, RequestEdit::Url("http://changed.example/".into()))
        .await
        .unwrap();
    assert_eq!(
        b.request(req).await.unwrap().request.url,
        "http://a.example/"
    );
    assert!(!b.request(req).await.unwrap().dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_opens_of_one_root_yield_one_engine() {
    let reg = Arc::new(registry());
    let (dir, _) = on_disk(&reg).await;
    // Drop the creating session so both opens race on a fresh load.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let path = dir.path().to_path_buf();
    let (r1, r2) = (Arc::clone(&reg), Arc::clone(&reg));
    let (p1, p2) = (path.clone(), path.clone());
    let (a, b) = tokio::join!(
        tokio::spawn(async move { r1.open(&p1).await }),
        tokio::spawn(async move { r2.open(&p2).await })
    );
    let (a, b) = (a.unwrap().unwrap().0, b.unwrap().unwrap().0);
    assert!(Arc::ptr_eq(&a, &b));

    // One watcher: an external edit reaches the shared engine's subscribers once per change.
    let mut rx = a.subscribe();
    let file = a.item_file(a.tree().await.unwrap().nodes[0].id).unwrap();
    let meta = if file.is_dir() {
        file.join("_collection.yaml")
    } else {
        file
    };
    let text = std::fs::read_to_string(&meta).unwrap();
    std::fs::write(&meta, format!("{text}x-touched: 1\n")).unwrap();
    let first = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await;
    assert!(first.is_ok(), "watcher reported the change");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_open_is_not_cached_and_does_not_disturb_other_engines() {
    let reg = registry();
    let (good, _) = on_disk(&reg).await;
    let kept = reg.open(good.path()).await.unwrap().0;

    let bad = tempfile::tempdir().unwrap();
    std::fs::write(
        bad.path().join("sendrook.yaml"),
        "format_version: [not yaml",
    )
    .unwrap();
    assert!(reg.open(bad.path()).await.is_err());

    let (fixed, _) = on_disk(&registry()).await;
    std::fs::remove_file(bad.path().join("sendrook.yaml")).unwrap();
    copy_dir(fixed.path(), bad.path());
    let reopened = reg.open(bad.path()).await.unwrap().0;
    assert!(!Arc::ptr_eq(&reopened, &kept));
    assert!(Arc::ptr_eq(&reg.open(good.path()).await.unwrap().0, &kept));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_engine_of_a_registry_shares_runtime_console_and_settings() {
    let reg = registry();
    let (one, _) = on_disk(&reg).await;
    let (two, _) = on_disk(&reg).await;
    let a = reg.open(one.path()).await.unwrap().0;
    let b = reg.open(two.path()).await.unwrap().0;
    assert!(!Arc::ptr_eq(&a, &b));
    assert!(Arc::ptr_eq(a.shared(), b.shared()));
    let before = b.user_settings_snapshot();
    let mut s = a.user_settings_snapshot().settings;
    s.editor_font_size += 1;
    a.set_user_settings_checked(s, before.revision).unwrap();
    assert_eq!(b.user_settings_snapshot().revision, before.revision + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_every_handle_ends_the_session_and_its_watcher() {
    let reg = registry();
    let (dir, _) = on_disk(&reg).await;
    let first = reg.open(dir.path()).await.unwrap().0;
    let mut rx = first.subscribe();
    let weak = Arc::downgrade(&first);
    drop(first);
    let mut closed = false;
    for _ in 0..250 {
        match rx.try_recv() {
            Err(TryRecvError::Closed) => {
                closed = true;
                break;
            }
            _ => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    assert!(
        weak.upgrade().is_none(),
        "registry must not keep the engine alive"
    );
    assert!(closed, "old engine and its watcher stopped");

    let second = reg.open(dir.path()).await.unwrap().0;
    assert!(weak.upgrade().is_none());
    assert_eq!(Arc::strong_count(&second), 1);
}

#[test]
fn standalone_engines_keep_their_own_shared_state() {
    let a = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let b = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    assert!(!Arc::ptr_eq(a.shared(), b.shared()));
    let reg = registry();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (dir, _) = rt.block_on(on_disk(&reg));
    let c = rt.block_on(reg.open(dir.path())).unwrap().0;
    assert!(!Arc::ptr_eq(a.shared(), c.shared()));
}
