// AC-05.a–f: files under `specs/` changed outside the app raise `SpecChanged {path,
// revision}` (`None` once deleted) within 2 s, once per path per burst, and never a
// `WorkspaceEvent`; the app's own `spec_save` raises none for the revision it wrote;
// collection files still reload as before. Spec texts are written inline.

use std::fs;
use std::path::Path;
use std::time::Duration;

use sendrook_engine::Engine;
use sendrook_model::{SpecChanged, WorkspaceEvent};
use sendrook_workspace::spec_revision;
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, sleep, timeout};

use super::{BUDGET, DISK_URL, QUIET, login_file, open, workspace_with, write_url};

const PETS: &str = "specs/pets.yaml";
const V1: &str = "openapi: 3.0.3\ninfo:\n  title: Pets API\n  version: 1.0.0\npaths: {}\n";
const V2: &str = "openapi: 3.0.3\ninfo:\n  title: Pets API\n  version: 2.0.0\npaths: {}\n";

/// Workspace at `root` with request `Login` and `specs/pets.yaml` = `V1`, opened in a
/// fresh engine whose watcher has settled.
async fn watched(root: &Path) -> (Engine, Receiver<WorkspaceEvent>) {
    workspace_with(root, &["Login"]).await;
    put(root, PETS, V1);
    open(root).await
}

/// Writes `text` to `rel` under `root`, as another program would.
fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// Every value received during `window`.
async fn collect<T: Clone>(rx: &mut Receiver<T>, window: Duration) -> Vec<T> {
    let deadline = Instant::now() + window;
    let mut out = vec![];
    while let Ok(Ok(v)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        out.push(v);
    }
    out
}

/// The first `SpecChanged` within the budget.
async fn next(rx: &mut Receiver<SpecChanged>) -> SpecChanged {
    timeout(BUDGET, rx.recv())
        .await
        .unwrap_or_else(|_| panic!("no SpecChanged within {BUDGET:?}"))
        .unwrap()
}

fn of(events: &[SpecChanged], path: &str) -> Vec<SpecChanged> {
    events.iter().filter(|e| e.path == path).cloned().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_outside_write_raises_one_spec_changed_with_the_new_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    put(dir.path(), PETS, V2);
    assert_eq!(
        next(&mut rx).await,
        SpecChanged {
            path: PETS.into(),
            revision: Some(spec_revision(V2.as_bytes())),
        }
    );
    let more = collect(&mut rx, QUIET).await;
    assert_eq!(of(&more, PETS), vec![], "more than one event");
}

/// An event for a spec whose bytes are those it had when watching started (a late
/// event of an earlier write, a rewrite of the same text) is no change; a real edit
/// after it still is.
#[tokio::test(flavor = "multi_thread")]
async fn spec_left_as_it_was_at_start_raises_no_spec_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    put(dir.path(), PETS, V1);
    let got = collect(&mut rx, QUIET).await;
    assert_eq!(of(&got, PETS), vec![], "unchanged spec reported");
    put(dir.path(), PETS, V2);
    assert_eq!(
        next(&mut rx).await,
        SpecChanged {
            path: PETS.into(),
            revision: Some(spec_revision(V2.as_bytes())),
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_outside_spec_write_raises_no_workspace_event() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, mut events) = watched(dir.path()).await;
    let before = engine.tree().await.unwrap();
    let mut rx = engine.subscribe_specs();
    put(dir.path(), PETS, V2);
    next(&mut rx).await;
    let got = collect(&mut events, QUIET).await;
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(engine.tree().await.unwrap(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_five_writes_in_100_ms_raise_one_event_with_the_last_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    let mut last = String::new();
    for i in 0..5 {
        last = format!("{V1}# write {i}\n");
        put(dir.path(), PETS, &last);
        sleep(Duration::from_millis(20)).await;
    }
    let got = of(&collect(&mut rx, QUIET).await, PETS);
    assert_eq!(
        got,
        vec![SpecChanged {
            path: PETS.into(),
            revision: Some(spec_revision(last.as_bytes())),
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_delete_has_no_revision_new_file_has_one() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    fs::remove_file(dir.path().join(PETS)).unwrap();
    assert_eq!(
        next(&mut rx).await,
        SpecChanged {
            path: PETS.into(),
            revision: None,
        }
    );
    put(dir.path(), "specs/new.yaml", V1);
    let new = next(&mut rx).await;
    assert_eq!(new.path, "specs/new.yaml");
    assert!(new.revision.is_some(), "{new:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_own_save_raises_no_spec_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    let rev = engine.spec_save(PETS, V2, None).await.unwrap();
    let got = collect(&mut rx, QUIET).await;
    assert!(
        got.iter()
            .all(|e| e.revision.as_deref() != Some(rev.as_str())),
        "{got:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_outside_collection_write_still_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, mut events) = watched(dir.path()).await;
    let id = engine.tree().await.unwrap().nodes[0].children[0].id;
    write_url(&login_file(dir.path()), DISK_URL);
    let event = timeout(BUDGET, events.recv())
        .await
        .expect("no WorkspaceEvent within the budget")
        .unwrap();
    assert!(event.changed.contains(&id), "{event:?}");
    assert_eq!(engine.request(id).await.unwrap().request.url, DISK_URL);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_outside_revert_to_the_own_saved_bytes_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    let own = engine.spec_save(PETS, V2, None).await.unwrap();
    let other = format!("{V1}# outside\n");
    put(dir.path(), PETS, &other);
    assert_eq!(
        next(&mut rx).await.revision,
        Some(spec_revision(other.as_bytes()))
    );
    put(dir.path(), PETS, V2);
    assert_eq!(next(&mut rx).await.revision, Some(own));
}

// Named pipes in a folder exist on Unix only.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_fifo_under_specs_does_not_block_a_collection_reload() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, mut events) = watched(dir.path()).await;
    let mut rx = engine.subscribe_specs();
    let id = engine.tree().await.unwrap().nodes[0].children[0].id;
    // Seen once the watcher is past every earlier batch.
    put(dir.path(), PETS, V2);
    next(&mut rx).await;
    // Made outside and moved in: the move is a change the watcher always sees.
    let fifo = dir.path().join("pipe");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    fs::rename(&fifo, dir.path().join("specs/pipe.yaml")).unwrap();
    write_url(&login_file(dir.path()), DISK_URL);
    let event = timeout(BUDGET, events.recv())
        .await
        .expect("no WorkspaceEvent within the budget")
        .unwrap();
    assert!(event.changed.contains(&id), "{event:?}");
    let got = of(&collect(&mut rx, QUIET).await, "specs/pipe.yaml");
    assert!(got.is_empty(), "{got:?}");
}
