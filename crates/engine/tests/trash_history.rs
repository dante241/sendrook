//! History of a workspace as the workspace manager sees it: its size in the workspace
//! details, dropped with the folder when it goes to the bin (unless another workspace
//! shares its id) and cleared on request.

#[path = "acceptance_m4b/common.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use sendrook_engine::{Engine, EngineShared, WorkspaceRegistry};
use sendrook_model::{HistoryChanged, Id};
use sendrook_storage::History;
use sendrook_storage::MemoryStore;
use sendrook_workspace::TrashBin;
use tempfile::TempDir;

/// `cv-api` (4 entries) and `billing` (2 entries) in the history of `data`, both on disk
/// and listed as recent; `twin` (a copy of `cv-api`, same id) on disk too.
struct Shelf {
    _store: Arc<MemoryStore>,
    data: TempDir,
    _parent: TempDir,
    cv: PathBuf,
    twin: PathBuf,
    billing: PathBuf,
    cv_id: Id,
    billing_id: Id,
    shared: Arc<EngineShared>,
    registry: WorkspaceRegistry,
}

/// The shelf with `bin`; `twin` is listed as recent when `twin_recent`.
fn shelf(bin: Arc<FakeBin>, twin_recent: bool) -> Shelf {
    let base = dead_base();
    let (cv_ws, _) = cv_api(&base, vec![]);
    let (billing_ws, _) = billing(&base);
    let parent = tempfile::tempdir().unwrap();
    let (cv, twin, bill) = (
        parent.path().join("cv-api"),
        parent.path().join("cv-api-copy"),
        parent.path().join("billing"),
    );
    save_workspace(&cv, &cv_ws);
    save_workspace(&twin, &cv_ws);
    save_workspace(&bill, &billing_ws);
    let mut recent: Vec<&Path> = vec![&cv, &bill];
    if twin_recent {
        recent.push(&twin);
    }

    let data = tempfile::tempdir().unwrap();
    {
        let h = History::open(&data.path().join("history.sqlite")).unwrap();
        let now = now_ms();
        seed(&h, cv_ws.id, 4, now);
        seed(&h, billing_ws.id, 2, now);
    }
    let recent: Vec<String> = recent.iter().map(|p| p.display().to_string()).collect();
    std::fs::write(
        data.path().join("settings.json"),
        serde_json::json!({ "recent_workspaces": recent }).to_string(),
    )
    .unwrap();
    let store = secrets();
    let shared = EngineShared::new(opts(&store, data.path())).unwrap();
    let _ = Engine::with_shared(shared.clone()).with_trash(bin as Arc<dyn TrashBin>);
    Shelf {
        _store: store,
        data,
        _parent: parent,
        cv,
        twin,
        billing: bill,
        cv_id: cv_ws.id,
        billing_id: billing_ws.id,
        registry: WorkspaceRegistry::new(shared.clone()),
        shared,
    }
}

impl Shelf {
    /// Entries of `cv-api` and `billing`, through a second connection to the file.
    fn counts(&self) -> (u32, u32) {
        let h = History::open(&self.data.path().join("history.sqlite")).unwrap();
        (
            h.stats(self.cv_id).unwrap().entries,
            h.stats(self.billing_id).unwrap().entries,
        )
    }
}

#[tokio::test]
async fn trashing_a_workspace_drops_only_its_history() {
    let s = shelf(FakeBin::new(false), false);
    let mut changes = s.shared.subscribe_history();
    s.registry.trash(&s.cv).await.unwrap();
    assert!(!s.cv.exists());
    assert_eq!(s.counts(), (0, 2));
    let changed: HistoryChanged = changes.try_recv().expect("a history change");
    assert_eq!(changed.workspace_id, Some(s.cv_id));
}

#[tokio::test]
async fn a_failing_bin_keeps_the_history() {
    let s = shelf(FakeBin::new(true), false);
    let err = s.registry.trash(&s.cv).await.unwrap_err();
    assert_eq!(err.code(), "workspace.trash_unavailable");
    assert!(s.cv.exists());
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn a_recent_workspace_with_the_same_id_keeps_the_history() {
    let s = shelf(FakeBin::new(false), true);
    s.registry.trash(&s.cv).await.unwrap();
    assert!(!s.cv.exists());
    assert!(s.twin.exists());
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn an_open_workspace_with_the_same_id_keeps_the_history() {
    let s = shelf(FakeBin::new(false), false);
    let (_twin, _) = s.registry.open(&s.twin).await.unwrap();
    s.registry.trash(&s.cv).await.unwrap();
    assert!(!s.cv.exists());
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn trashing_an_open_workspace_is_refused_and_keeps_the_history() {
    let s = shelf(FakeBin::new(false), false);
    let (_cv, _) = s.registry.open(&s.cv).await.unwrap();
    let err = s.registry.trash(&s.cv).await.unwrap_err();
    assert_eq!(err.code(), "workspace.in_use");
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn clearing_one_workspace_from_the_manager() {
    let s = shelf(FakeBin::new(false), false);
    let mut changes = s.shared.subscribe_history();
    assert_eq!(s.registry.history_clear(&s.cv).await.unwrap(), 4);
    assert!(s.cv.exists());
    assert_eq!(s.counts(), (0, 2));
    let changed = changes.try_recv().expect("a history change");
    assert_eq!(changed.workspace_id, Some(s.cv_id));
    assert_eq!(s.registry.history_clear(&s.cv).await.unwrap(), 0);
}

#[tokio::test]
async fn clearing_an_open_workspace_from_the_manager() {
    let s = shelf(FakeBin::new(false), false);
    let (engine, _) = s.registry.open(&s.billing).await.unwrap();
    assert_eq!(s.registry.history_clear(&s.billing).await.unwrap(), 2);
    assert_eq!(s.counts(), (4, 0));
    assert!(list_all(&engine, None).await.is_empty());
}

#[tokio::test]
async fn workspace_details_show_the_history_size() {
    let s = shelf(FakeBin::new(false), false);
    let cv = s
        .registry
        .info(&s.cv)
        .await
        .unwrap()
        .history
        .expect("stats");
    assert_eq!(cv.entries, 4);
    assert!(cv.bytes > 0);
    let bill = s
        .registry
        .info(&s.billing)
        .await
        .unwrap()
        .history
        .expect("stats");
    assert_eq!(bill.entries, 2);
    assert!(bill.bytes > 0);
    s.registry.history_clear(&s.cv).await.unwrap();
    let cv = s
        .registry
        .info(&s.cv)
        .await
        .unwrap()
        .history
        .expect("stats");
    assert_eq!(cv.entries, 0);
}

#[tokio::test]
async fn workspace_details_have_no_history_size_when_history_is_off() {
    let base = dead_base();
    let (ws, _) = cv_api(&base, vec![]);
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    newer_db(&data.path().join("history.sqlite"), 99);
    let store = secrets();
    let shared = EngineShared::new(opts(&store, data.path())).unwrap();
    assert!(shared.history_error().is_some());
    let registry = WorkspaceRegistry::new(shared);
    let info = registry.info(dir.path()).await.unwrap();
    assert_eq!(info.history, None);
}
