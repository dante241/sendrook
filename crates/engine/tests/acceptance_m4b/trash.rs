//! AC-14: trashing a workspace drops its history (unless the bin fails or another recent
//! workspace shares its id); clearing one workspace's history from the registry.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, WorkspaceRegistry};
use sendrook_model::Id;
use sendrook_storage::History;
use sendrook_storage::MemoryStore;
use sendrook_workspace::TrashBin;
use tempfile::TempDir;

use crate::m4b::common::*;

/// `cv-api` (4 entries) and `billing` (2 entries) in the history of `data`, both on disk
/// and listed as recent; `twin` (a second copy of `cv-api`, same id) too when asked.
struct Shelf {
    _store: Arc<MemoryStore>,
    data: TempDir,
    _parent: TempDir,
    cv: PathBuf,
    twin: PathBuf,
    cv_id: Id,
    billing_id: Id,
    registry: WorkspaceRegistry,
}

fn shelf(bin: Arc<FakeBin>, with_twin: bool) -> Shelf {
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
    save_workspace(&bill, &billing_ws);
    let mut recent: Vec<&Path> = vec![&cv, &bill];
    if with_twin {
        save_workspace(&twin, &cv_ws);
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
    // The bin lives on the shared state: every engine of the registry sees it.
    let _ = Engine::with_shared(shared.clone()).with_trash(bin as Arc<dyn TrashBin>);
    Shelf {
        _store: store,
        data,
        _parent: parent,
        cv,
        twin,
        cv_id: cv_ws.id,
        billing_id: billing_ws.id,
        registry: WorkspaceRegistry::new(shared),
    }
}

impl Shelf {
    /// Entries of `cv-api` and `billing`, read from the file after the registry closed.
    fn counts(self) -> (u32, u32) {
        let Shelf {
            data,
            registry,
            cv_id,
            billing_id,
            ..
        } = self;
        drop(registry);
        let h = History::open(&data.path().join("history.sqlite")).unwrap();
        (
            h.stats(cv_id).unwrap().entries,
            h.stats(billing_id).unwrap().entries,
        )
    }
}

#[tokio::test]
async fn ac14_a_trash_drops_the_workspace_history() {
    let s = shelf(FakeBin::new(false), false);
    s.registry.trash(&s.cv).await.unwrap();
    assert!(!s.cv.exists());
    assert_eq!(s.counts(), (0, 2));
}

#[tokio::test]
async fn ac14_b_failing_bin_keeps_the_history() {
    let s = shelf(FakeBin::new(true), false);
    assert!(s.registry.trash(&s.cv).await.is_err());
    assert!(s.cv.exists());
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn ac14_c_same_id_elsewhere_keeps_the_history() {
    let s = shelf(FakeBin::new(false), true);
    s.registry.trash(&s.cv).await.unwrap();
    assert!(s.twin.exists());
    assert_eq!(s.counts(), (4, 2));
}

#[tokio::test]
async fn ac14_d_clear_one_workspace_from_the_registry() {
    let s = shelf(FakeBin::new(false), false);
    assert_eq!(s.registry.history_clear(&s.cv).await.unwrap(), 4);
    assert!(s.cv.exists());
    assert_eq!(s.counts(), (0, 2));
}
