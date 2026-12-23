//! The open workspace follows its files: changes made outside the app reload the
//! model and are broadcast once per burst; requests with unsaved edits are marked
//! in conflict instead of being overwritten; the app's own writes raise no conflict.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sendrook_engine::Engine;
use sendrook_model::{
    ConflictChoice, ConflictKind, Id, NewItem, ParentRef, Request, RequestEdit, WorkspaceEvent,
    WorkspaceTemplate, from_yaml, to_yaml,
};
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, sleep, timeout};

#[path = "watch_support/spec.rs"]
mod spec;

const USERS: &str = "collections/users";
/// External changes must be reported within this long.
const BUDGET: Duration = Duration::from_secs(2);
/// How long to listen when expecting no event (longer than the budget).
const QUIET: Duration = Duration::from_millis(2500);

/// Workspace at `root` with collection "Users" holding requests `names`
/// (written by a separate engine, so the watched session starts from disk).
async fn workspace_with(root: &Path, names: &[&str]) -> Vec<Id> {
    let setup = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    setup
        .create_workspace(root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (users, _) = setup
        .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
        .await
        .unwrap();
    let mut ids = vec![];
    for name in names {
        let (id, _) = setup
            .create_item(ParentRef::Collection(users), NewItem::Request, name, None)
            .await
            .unwrap();
        ids.push(id);
    }
    ids
}

/// Opens `root` in a fresh engine and subscribes to its events.
async fn open(root: &Path) -> (Engine, Receiver<WorkspaceEvent>) {
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine.open_workspace(root).await.unwrap();
    let rx: Receiver<WorkspaceEvent> = engine.subscribe();
    // Let the platform watcher settle before touching files.
    sleep(Duration::from_millis(300)).await;
    (engine, rx)
}

fn login_file(root: &Path) -> PathBuf {
    root.join(USERS).join("login.req.yaml")
}

fn read_request(path: &Path) -> Request {
    from_yaml(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Rewrites the request file at `path` with `url`, as another process would.
fn write_url(path: &Path, url: &str) {
    let mut request = read_request(path);
    request.url = url.into();
    fs::write(path, to_yaml(&request).unwrap()).unwrap();
}

/// Every event received until `deadline`.
async fn events_until(rx: &mut Receiver<WorkspaceEvent>, deadline: Instant) -> Vec<WorkspaceEvent> {
    let mut out = vec![];
    while let Ok(Ok(event)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        out.push(event);
    }
    out
}

/// The first event matching `pred` received within the budget from now.
async fn event_where(
    rx: &mut Receiver<WorkspaceEvent>,
    pred: impl Fn(&WorkspaceEvent) -> bool,
) -> WorkspaceEvent {
    let deadline = Instant::now() + BUDGET;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(event)) if pred(&event) => return event,
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => panic!("event channel failed: {e}"),
            Err(_) => panic!("no matching WorkspaceEvent within {BUDGET:?}"),
        }
    }
}

const DISK_URL: &str = "https://disk.example.com/v2/login";
const DRAFT_URL: &str = "https://draft.example.com/login";

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_a_external_rewrite_is_reported_and_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, mut rx) = open(dir.path()).await;

    write_url(&login_file(dir.path()), DISK_URL);
    let event = event_where(&mut rx, |e| e.changed.contains(&id)).await;
    assert!(event.changed.contains(&id));

    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.request.url, DISK_URL);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_b_external_rewrite_of_a_drafted_request_is_a_conflict_and_keeps_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, mut rx) = open(dir.path()).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();

    write_url(&login_file(dir.path()), DISK_URL);
    let event = event_where(&mut rx, |e| {
        e.conflicts.contains(&(id, ConflictKind::ChangedOnDisk))
    })
    .await;
    assert!(event.conflicts.contains(&(id, ConflictKind::ChangedOnDisk)));

    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(draft.request.url, DRAFT_URL);
    assert!(draft.dirty);
}

/// Engine with `id` drafted to `DRAFT_URL` and its file rewritten to `DISK_URL`.
async fn changed_on_disk_conflict(root: &Path) -> (Engine, Id) {
    let id = workspace_with(root, &["Login"]).await[0];
    let (engine, mut rx) = open(root).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    write_url(&login_file(root), DISK_URL);
    event_where(&mut rx, |e| {
        e.conflicts.contains(&(id, ConflictKind::ChangedOnDisk))
    })
    .await;
    (engine, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_c_keep_mine_keeps_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = changed_on_disk_conflict(dir.path()).await;

    let kept = engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    assert_eq!(kept.request.url, DRAFT_URL);
    assert!(kept.dirty);

    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.request.url, DRAFT_URL);
    assert!(draft.dirty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_c_take_disk_drops_the_draft_and_returns_the_disk_version() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, id) = changed_on_disk_conflict(dir.path()).await;

    let taken = engine
        .resolve_conflict(id, ConflictChoice::TakeDisk)
        .await
        .unwrap();
    assert_eq!(taken.request.url, DISK_URL);
    assert!(!taken.dirty);
    assert_eq!(taken.conflict, None);

    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.request.url, DISK_URL);
    assert!(!draft.dirty);
    assert_eq!(draft.conflict, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_versions_are_the_start_the_disk_and_the_tab() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, mut rx) = open(dir.path()).await;
    let start = engine.request(id).await.unwrap().request;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    let conflicted = |e: &WorkspaceEvent| e.conflicts.contains(&(id, ConflictKind::ChangedOnDisk));
    write_url(&login_file(dir.path()), DISK_URL);
    event_where(&mut rx, conflicted).await;

    let versions = engine.request_conflict(id).await.unwrap();
    assert_eq!(versions.file.as_deref(), Some("login.req.yaml"));
    assert_eq!(versions.base.as_ref(), Some(&start));
    assert_eq!(versions.disk.map(|r| r.url).as_deref(), Some(DISK_URL));
    assert_eq!(versions.mine.url, DRAFT_URL);

    // A second change on disk keeps the version both sides started from.
    write_url(&login_file(dir.path()), "https://second.example/");
    event_where(&mut rx, conflicted).await;
    let again = engine.request_conflict(id).await.unwrap();
    assert_eq!(again.base.as_ref(), Some(&start));
    assert_eq!(
        again.disk.map(|r| r.url).as_deref(),
        Some("https://second.example/")
    );

    // Settled: nothing left to compare against.
    engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    assert_eq!(engine.request_conflict(id).await.unwrap().base, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_d_saving_from_the_app_raises_no_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, mut rx) = open(dir.path()).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();

    engine.save_request(id).await.unwrap();
    assert_eq!(read_request(&login_file(dir.path())).url, DRAFT_URL);

    let events = events_until(&mut rx, Instant::now() + QUIET).await;
    for event in &events {
        assert!(
            event.conflicts.is_empty(),
            "conflict event after own save: {event:?}"
        );
    }
    assert_eq!(engine.request(id).await.unwrap().conflict, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_e_external_delete_of_a_drafted_request_then_keep_mine_and_save_recreates_it() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, mut rx) = open(dir.path()).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();

    let file = login_file(dir.path());
    fs::remove_file(&file).unwrap();
    let event = event_where(&mut rx, |e| {
        e.conflicts.contains(&(id, ConflictKind::DeletedOnDisk))
    })
    .await;
    assert!(event.conflicts.contains(&(id, ConflictKind::DeletedOnDisk)));
    let draft = engine.request(id).await.unwrap();
    assert_eq!(draft.conflict, Some(ConflictKind::DeletedOnDisk));
    assert_eq!(draft.request.url, DRAFT_URL);

    engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
    assert!(file.is_file(), "{} recreated", file.display());
    let saved = read_request(&file);
    assert_eq!(saved.id, id);
    assert_eq!(saved.url, DRAFT_URL);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_f_writes_inside_the_local_dir_raise_no_event() {
    let dir = tempfile::tempdir().unwrap();
    workspace_with(dir.path(), &["Login"]).await;
    let (_engine, mut rx) = open(dir.path()).await;

    let local = dir.path().join(".sendrook");
    fs::create_dir_all(&local).unwrap();
    fs::write(local.join("state.yaml"), "tabs: []\n").unwrap();

    let events = events_until(&mut rx, Instant::now() + QUIET).await;
    assert!(
        events.is_empty(),
        "events for .sendrook/ writes: {events:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_15_g_fifty_files_changed_at_once_raise_exactly_one_event() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..50).map(|n| format!("Request {n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let ids = workspace_with(dir.path(), &names).await;
    let (engine, mut rx) = open(dir.path()).await;

    let users = dir.path().join(USERS);
    for n in 0..50 {
        write_url(
            &users.join(format!("request-{n}.req.yaml")),
            &format!("https://disk.example.com/{n}"),
        );
    }

    let events = events_until(&mut rx, Instant::now() + QUIET).await;
    assert_eq!(events.len(), 1, "events: {events:?}");
    for id in &ids {
        assert!(events[0].changed.contains(id), "{id} in changed");
    }
    let draft = engine.request(ids[49]).await.unwrap();
    assert_eq!(draft.request.url, "https://disk.example.com/49");
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_the_disk_version_of_a_request_deleted_on_disk_removes_it_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let ids = workspace_with(dir.path(), &["Login", "Other"]).await;
    let (id, other) = (ids[0], ids[1]);
    let (engine, mut rx) = open(dir.path()).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    let file = login_file(dir.path());
    fs::remove_file(&file).unwrap();
    event_where(&mut rx, |e| {
        e.conflicts.contains(&(id, ConflictKind::DeletedOnDisk))
    })
    .await;

    engine
        .resolve_conflict(id, ConflictChoice::TakeDisk)
        .await
        .unwrap();
    let event = event_where(&mut rx, |e| e.removed.contains(&id)).await;
    assert!(event.tree.nodes[0].children.iter().all(|n| n.id != id));
    assert!(engine.request(id).await.is_err(), "request left the model");

    // Saving anything afterwards must not bring the deleted file back.
    engine
        .edit_request(other, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    engine.save_request(other).await.unwrap();
    assert!(!file.exists(), "{} recreated", file.display());
    let tree = engine.tree().await.unwrap();
    assert!(tree.nodes[0].children.iter().all(|n| n.id != id));
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_before_the_watcher_reloads_marks_a_conflict_instead_of_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, _rx) = open(dir.path()).await;
    engine
        .edit_request(id, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    let file = login_file(dir.path());

    // Saved right away, well before the watcher reports the external write.
    write_url(&file, DISK_URL);
    let draft = engine.save_request(id).await.unwrap();

    assert_eq!(draft.conflict, Some(ConflictKind::ChangedOnDisk));
    assert_eq!(draft.request.url, DRAFT_URL);
    assert!(draft.dirty);
    assert_eq!(read_request(&file).url, DISK_URL, "external change kept");

    // Keeping mine then saving writes it.
    engine
        .resolve_conflict(id, ConflictChoice::KeepMine)
        .await
        .unwrap();
    let saved = engine.save_request(id).await.unwrap();
    assert_eq!(saved.conflict, None);
    assert_eq!(read_request(&file).url, DRAFT_URL);
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_one_request_before_the_watcher_reloads_keeps_an_external_change_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let ids = workspace_with(dir.path(), &["Login", "Other"]).await;
    let (id, other) = (ids[0], ids[1]);
    let (engine, _rx) = open(dir.path()).await;
    engine
        .edit_request(other, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();

    write_url(&login_file(dir.path()), DISK_URL);
    let saved = engine.save_request(other).await.unwrap();

    assert_eq!(saved.conflict, None);
    assert_eq!(saved.request.url, DRAFT_URL);
    assert_eq!(read_request(&login_file(dir.path())).url, DISK_URL);
    assert_eq!(engine.request(id).await.unwrap().request.url, DISK_URL);
    let other_file = dir.path().join(USERS).join("other.req.yaml");
    assert_eq!(read_request(&other_file).url, DRAFT_URL);
}

#[tokio::test(flavor = "multi_thread")]
async fn item_file_answers_while_the_watcher_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    // Enough files that reloading takes a while.
    let users = dir.path().join(USERS);
    let mut request = read_request(&login_file(dir.path()));
    for n in 0..2000 {
        request.id = Id::new();
        request.name = format!("Bulk {n}");
        fs::write(
            users.join(format!("bulk-{n}.req.yaml")),
            to_yaml(&request).unwrap(),
        )
        .unwrap();
    }
    let (engine, mut rx) = open(dir.path()).await;

    write_url(&login_file(dir.path()), DISK_URL);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut calls = 0;
    loop {
        engine.item_file(id).unwrap();
        calls += 1;
        match rx.try_recv() {
            Ok(event) if event.changed.contains(&id) => break,
            _ if Instant::now() > deadline => panic!("no reload within 10 s"),
            _ => sleep(Duration::from_millis(1)).await,
        }
    }
    assert!(calls > 1);
}

/// Polls `engine.item_file(id)` until `pred` holds on it, within the budget.
async fn item_file_until(
    engine: &Engine,
    id: Id,
    pred: impl Fn(&Result<PathBuf, sendrook_engine::EngineError>) -> bool,
) {
    let deadline = Instant::now() + BUDGET;
    while !pred(&engine.item_file(id)) {
        assert!(Instant::now() < deadline, "item_file never matched");
        sleep(Duration::from_millis(20)).await;
    }
}

/// Engine with `Login` drafted and its file deleted on disk (conflict raised);
/// returns the ids of `Login` and `Other` and the deleted file's bytes.
async fn deleted_on_disk_conflict(
    root: &Path,
) -> (Engine, Receiver<WorkspaceEvent>, Id, Id, Vec<u8>) {
    let ids = workspace_with(root, &["Login", "Other"]).await;
    let (engine, mut rx) = open(root).await;
    engine
        .edit_request(ids[0], RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    let bytes = fs::read(login_file(root)).unwrap();
    fs::remove_file(login_file(root)).unwrap();
    event_where(&mut rx, |e| {
        e.conflicts.contains(&(ids[0], ConflictKind::DeletedOnDisk))
    })
    .await;
    (engine, rx, ids[0], ids[1], bytes)
}

#[tokio::test(flavor = "multi_thread")]
async fn taking_the_disk_version_keeps_a_request_whose_deleted_file_came_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = login_file(dir.path());
    let (engine, _rx, id, other, bytes) = deleted_on_disk_conflict(dir.path()).await;
    fs::write(&file, &bytes).unwrap();
    item_file_until(&engine, id, Result::is_ok).await;

    engine
        .resolve_conflict(id, ConflictChoice::TakeDisk)
        .await
        .unwrap();
    assert!(!engine.request(id).await.unwrap().dirty);

    engine
        .edit_request(other, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    engine.save_request(other).await.unwrap();
    assert_eq!(fs::read(&file).unwrap(), bytes, "restored file kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn discarding_the_draft_of_a_request_deleted_on_disk_removes_it_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, mut rx, id, other, _) = deleted_on_disk_conflict(dir.path()).await;

    engine.discard_draft(id).await.unwrap();
    // At once, not on some later reload of the watcher.
    assert!(engine.request(id).await.is_err(), "request left the model");
    event_where(&mut rx, |e| e.removed.contains(&id)).await;

    engine
        .edit_request(other, RequestEdit::Url(DRAFT_URL.into()))
        .await
        .unwrap();
    engine.save_request(other).await.unwrap();
    assert!(!login_file(dir.path()).exists(), "deleted file recreated");
}

#[tokio::test(flavor = "multi_thread")]
async fn item_file_follows_a_file_renamed_outside_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let id = workspace_with(dir.path(), &["Login"]).await[0];
    let (engine, _rx) = open(dir.path()).await;
    let moved = dir.path().join(USERS).join("sign-in.req.yaml");

    fs::rename(login_file(dir.path()), &moved).unwrap();

    item_file_until(&engine, id, |f| {
        f.as_ref()
            .is_ok_and(|p| dunce::canonicalize(p).ok() == dunce::canonicalize(&moved).ok())
    })
    .await;
}
