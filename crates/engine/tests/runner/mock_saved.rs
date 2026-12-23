//! Saved mocks in user settings, per workspace, through the public engine API. A module of
//! the `runner` test binary (no binary of its own).
//!
//! Clause map:
//! - AC-18.a: `mock_server_create("specs/users.yaml")` → `Users API mock`, port 4010,
//!   knobs 0/0, seed `None`, scoped to workspace A
//! - AC-18.b: same path again → same mock; second spec → 4011 `Pets API mock`; no title →
//!   `<stem> mock`
//! - AC-18.c: workspace B over the same settings lists none
//! - AC-18.d: saved port set to 0 through settings, `mock_start_saved` binds 127.0.0.1 with
//!   the saved knobs; unknown id → `mock.not_found`
//! - AC-18.e: `mock_update` while running and once stopped → `mock_servers()` has the knobs
//! - AC-18.f: `mock_server_delete` of a running mock frees its port, the entry is gone
//! - AC-18.g: no workspace file changes, `format_version` 10, an unknown settings key stays

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_mock::Mocks;
use sendrook_model::{Id, MockSource, SavedMock, UserSettings, WorkspaceTemplate};
use sendrook_spec::fixture::{MOCK_USERS, PETS_V1};
use tempfile::TempDir;
use tokio::net::TcpStream;

use crate::support::mock::{USERS, knobs, mocks_of, refused};

const PETS: &str = "specs/pets.yaml";
const BARE: &str = "specs/bare-api.yaml";
/// An OpenAPI document whose `info` has no `title`.
const NO_TITLE: &str = "openapi: 3.1.0\ninfo:\n  version: 1.0.0\npaths: {}\n";
/// Settings key no Sendrook version knows.
const UNKNOWN_KEY: &str = "future_setting";

/// An engine with one workspace open over the shared settings.
struct Ws {
    engine: Engine,
    mocks: Arc<Mocks>,
    id: Id,
    root: String,
}

/// Workspaces A (with `MOCK_USERS`, `PETS_V1` and a spec without title under `specs/`)
/// and B, whose engines share the settings file `file`, which holds `UNKNOWN_KEY`.
struct Fx {
    _tmp: TempDir,
    file: PathBuf,
    a: Ws,
    b: Ws,
}

async fn open(shared: &Arc<EngineShared>, parent: &Path, name: &str) -> Ws {
    let engine = Engine::with_shared(shared.clone());
    let dir = parent.join(name);
    engine
        .create_workspace(&dir, name, WorkspaceTemplate::Empty)
        .await
        .unwrap();
    // A new workspace starts at format 1; the manifest is moved to the current format 10
    // so AC-18.g can show the mock operations leave it there.
    let yaml = dir.join("sendrook.yaml");
    let text = fs::read_to_string(&yaml).unwrap();
    assert!(text.contains("format_version: 1\n"), "{text}");
    fs::write(
        &yaml,
        text.replace("format_version: 1\n", "format_version: 10\n"),
    )
    .unwrap();
    let snap = engine.open_workspace(&dir).await.unwrap();
    let id = sendrook_workspace::open(&dir).unwrap().workspace.id;
    assert_eq!(
        sendrook_workspace::open(&dir)
            .unwrap()
            .workspace
            .format_version,
        10
    );
    Ws {
        mocks: mocks_of(&engine),
        engine,
        id,
        root: snap.tree.root,
    }
}

async fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(tmp.path()).unwrap();
    let file = base.join("settings.json");
    fs::write(&file, format!(r#"{{"{UNKNOWN_KEY}": {{"kept": true}}}}"#)).unwrap();
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(file.clone()),
        data_dir: Some(base.join("data")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let a = open(&shared, &base, "A").await;
    let b = open(&shared, &base, "B").await;
    for (path, text) in [(USERS, MOCK_USERS), (PETS, PETS_V1), (BARE, NO_TITLE)] {
        let p = Path::new(&a.root).join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    Fx {
        _tmp: tmp,
        file,
        a,
        b,
    }
}

impl Fx {
    fn on_disk(&self) -> UserSettings {
        serde_json::from_slice(&fs::read(&self.file).unwrap()).unwrap()
    }

    /// Writes `edit` of the saved mock `id` through `set_user_settings_checked`.
    fn edit_saved(&self, id: Id, edit: impl FnOnce(&mut SavedMock)) {
        let snap = self.a.engine.user_settings_snapshot();
        let mut settings = snap.settings;
        let m = settings.mock_servers.iter_mut().find(|m| m.id == id);
        edit(m.unwrap());
        self.a
            .engine
            .set_user_settings_checked(settings, snap.revision)
            .unwrap();
    }
}

/// Every file under `root` with its bytes.
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    out
}

#[tokio::test]
async fn ac18_a_create_saves_a_mock_scoped_to_the_workspace() {
    let f = fx().await;
    let m =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    // `SavedMock {name: "Users API mock", source: Spec {path: "specs/users.yaml"},
    // port: 4010, knobs: 0/0, seed: None}` scoped `(workspace_id, root)` of A.
    assert_eq!(m.name, "Users API mock");
    assert_eq!(m.source, MockSource::Spec { path: USERS.into() });
    assert_eq!(m.port, 4010);
    assert_eq!(m.knobs, knobs(0, 0.0));
    assert_eq!(m.seed, None);
    assert_eq!(
        (m.workspace_id, m.root.as_str()),
        (f.a.id, f.a.root.as_str())
    );
    // `mock_servers()` has it; it lives in `UserSettings.mock_servers`.
    assert_eq!(f.a.mocks.mock_servers(&f.a.engine), vec![m.clone()]);
    assert_eq!(f.a.engine.user_settings().mock_servers, vec![m.clone()]);
    assert_eq!(f.on_disk().mock_servers, vec![m]);
}

#[tokio::test]
async fn ac18_b_create_is_idempotent_and_takes_the_next_port() {
    let f = fx().await;
    let users =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    // Same path again → same `id`, `mock_servers()` still one entry.
    let again =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    assert_eq!(again, users);
    assert_eq!(f.a.mocks.mock_servers(&f.a.engine), vec![users.clone()]);
    // Second spec (`specs/pets.yaml` = `PETS_V1`) → `port 4011`, name `Pets API mock`.
    let pets =
        f.a.mocks
            .mock_server_create(&f.a.engine, PETS)
            .await
            .unwrap();
    assert_ne!(pets.id, users.id);
    assert_eq!(pets.name, "Pets API mock");
    assert_eq!(pets.port, 4011);
    assert_eq!(pets.source, MockSource::Spec { path: PETS.into() });
    // Spec without `info.title` → name `<stem> mock`.
    let bare =
        f.a.mocks
            .mock_server_create(&f.a.engine, BARE)
            .await
            .unwrap();
    assert_eq!(bare.name, "bare-api mock");
    assert_eq!(bare.port, 4012);
    assert_eq!(f.a.mocks.mock_servers(&f.a.engine), vec![users, pets, bare]);
}

#[tokio::test]
async fn ac18_c_another_workspace_lists_none() {
    let f = fx().await;
    f.a.mocks
        .mock_server_create(&f.a.engine, USERS)
        .await
        .unwrap();
    // B: `mock_servers() == []`.
    assert_eq!(f.b.mocks.mock_servers(&f.b.engine), Vec::<SavedMock>::new());
    assert_eq!(f.a.mocks.mock_servers(&f.a.engine).len(), 1);
}

// D17: saved-mock ports are numbered per workspace, so B's first mock takes 4010 while
// A's mock holds it.
#[tokio::test]
async fn saved_mock_ports_are_numbered_per_workspace() {
    let f = fx().await;
    let a =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    assert_eq!(a.port, 4010);
    let p = Path::new(&f.b.root).join(USERS);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, MOCK_USERS).unwrap();
    let b =
        f.b.mocks
            .mock_server_create(&f.b.engine, USERS)
            .await
            .unwrap();
    assert_ne!(b.id, a.id);
    assert_eq!((b.workspace_id, b.port), (f.b.id, 4010));
}

#[tokio::test]
async fn ac18_d_start_saved_binds_loopback_with_saved_port_and_knobs() {
    let f = fx().await;
    let m =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    // The test sets the saved port to 0 through settings (D32), here with saved knobs too.
    f.edit_saved(m.id, |s| {
        s.port = 0;
        s.knobs = knobs(30, 0.0);
    });
    let info = f.a.mocks.mock_start_saved(&f.a.engine, m.id).await.unwrap();
    // `MockInfo {url: "http://127.0.0.1:<p>", p > 0, knobs = saved}`.
    assert!(info.port > 0, "{info:?}");
    assert_eq!(info.url, format!("http://127.0.0.1:{}", info.port));
    assert_eq!(info.knobs, knobs(30, 0.0));
    assert_eq!((info.id, info.running), (m.id, true));
    assert_eq!(info.name, "Users API mock");
    TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
    f.a.mocks.mock_stop(&f.a.engine, m.id).await.unwrap();
    // Unknown id → `mock.not_found`.
    let unknown = Id::new();
    let err =
        f.a.mocks
            .mock_start_saved(&f.a.engine, unknown)
            .await
            .unwrap_err();
    assert!(
        matches!(err, EngineError::MockNotFound { id } if id == unknown),
        "{err:?}"
    );
    assert_eq!(err.code(), "mock.not_found");
}

#[tokio::test]
async fn ac18_e_update_saves_knobs_running_and_stopped() {
    let f = fx().await;
    let m =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    f.edit_saved(m.id, |s| s.port = 0);
    f.a.mocks.mock_start_saved(&f.a.engine, m.id).await.unwrap();
    // `mock_update(id, {120, 5})` while running → `mock_servers()` has the new knobs.
    f.a.mocks
        .mock_update(&f.a.engine, m.id, knobs(120, 5.0))
        .await
        .unwrap();
    assert_eq!(
        f.a.mocks.mock_servers(&f.a.engine)[0].knobs,
        knobs(120, 5.0)
    );
    assert_eq!(f.on_disk().mock_servers[0].knobs, knobs(120, 5.0));
    // Once more after it stopped.
    f.a.mocks.mock_stop(&f.a.engine, m.id).await.unwrap();
    let info =
        f.a.mocks
            .mock_update(&f.a.engine, m.id, knobs(250, 10.0))
            .await
            .unwrap();
    assert!(!info.running);
    assert_eq!(
        f.a.mocks.mock_servers(&f.a.engine)[0].knobs,
        knobs(250, 10.0)
    );
    assert_eq!(f.on_disk().mock_servers[0].knobs, knobs(250, 10.0));
}

#[tokio::test]
async fn ac18_f_delete_stops_a_running_mock_and_removes_it() {
    let f = fx().await;
    let m =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    f.edit_saved(m.id, |s| s.port = 0);
    let info = f.a.mocks.mock_start_saved(&f.a.engine, m.id).await.unwrap();
    f.a.mocks
        .mock_server_delete(&f.a.engine, m.id)
        .await
        .unwrap();
    // The port is refused within 2 s, `mock_servers()` no longer has the entry.
    assert!(refused(info.port).await, "port {} still open", info.port);
    assert_eq!(f.a.mocks.mock_servers(&f.a.engine), Vec::<SavedMock>::new());
    assert!(f.on_disk().mock_servers.is_empty());
    assert!(f.a.mocks.mock_list(&f.a.engine).is_empty());
    // Unknown id → `mock.not_found`.
    let err =
        f.a.mocks
            .mock_server_delete(&f.a.engine, m.id)
            .await
            .unwrap_err();
    assert!(
        matches!(err, EngineError::MockNotFound { id } if id == m.id),
        "{err:?}"
    );
}

#[tokio::test]
async fn ac18_g_no_workspace_file_changes_and_unknown_settings_key_stays() {
    let f = fx().await;
    let root = Path::new(&f.a.root);
    let before = files(root);
    let m =
        f.a.mocks
            .mock_server_create(&f.a.engine, USERS)
            .await
            .unwrap();
    f.a.mocks
        .mock_server_create(&f.a.engine, PETS)
        .await
        .unwrap();
    f.a.mocks.mock_servers(&f.a.engine);
    f.edit_saved(m.id, |s| s.port = 0);
    f.a.mocks.mock_start_saved(&f.a.engine, m.id).await.unwrap();
    f.a.mocks
        .mock_update(&f.a.engine, m.id, knobs(120, 5.0))
        .await
        .unwrap();
    f.a.mocks
        .mock_server_delete(&f.a.engine, m.id)
        .await
        .unwrap();
    // The file list under the workspace root and the bytes of `sendrook.yaml` are unchanged.
    assert_eq!(files(root), before);
    // `format_version` 10.
    let ws = sendrook_workspace::open(root).unwrap().workspace;
    assert_eq!(ws.format_version, 10);
    // Settings keep an unknown key that was there (AR-12).
    let raw: serde_json::Value = serde_json::from_slice(&fs::read(&f.file).unwrap()).unwrap();
    assert_eq!(raw[UNKNOWN_KEY], serde_json::json!({"kept": true}));
    assert_eq!(f.on_disk().mock_servers.len(), 1);
}
