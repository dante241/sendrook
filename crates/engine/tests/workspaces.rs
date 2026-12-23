//! Recent-workspace management by path through `WorkspaceRegistry` (list, info, rename,
//! move, default environment, request defaults, forget, relocate, trash) and the default
//! environment applied when a workspace opens without an active one. In-memory secret
//! store, temporary settings file and data dir, fake bin: the OS Trash is never touched.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions, WorkspaceRegistry};
use sendrook_model::{
    Auth, Body, Collection, EnvColor, Environment, Extra, Folder, Id, Item, Request, RequestEdit,
    RequestSettings, SecretScope, SettingsTarget, Variable, Workspace,
};
use sendrook_platform::secrets::FallbackStore;
use sendrook_storage::{MemoryStore, SecretError, SecretStore, UnavailableStore, secret_key};
use sendrook_workspace::{FileIndex, TrashBin};
use tempfile::TempDir;

// ---------------------------------------------------------------- fixture

fn row(key: &str, secret: bool) -> Variable {
    Variable {
        key: key.into(),
        value: if secret { String::new() } else { "v".into() },
        enabled: true,
        prompt: false,
        secret,
        description: None,
        extra: Extra::new(),
    }
}

fn request(name: &str) -> Item {
    Item::Request(Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "GET".into(),
        url: "http://127.0.0.1:9/".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    })
}

struct Ids {
    request: Id,
    collection: Id,
    folder: Id,
    dev: Id,
    prod: Id,
}

/// `name` with collection `Api` (folder `Auth` holding 2 requests, a nested folder with 1,
/// plus 1 top-level request = 4 requests), environments `Dev` and `Production` (red); every
/// scope has a secret row.
fn fixture(name: &str) -> (Workspace, Ids) {
    let inner = Folder {
        id: Id::new(),
        name: "Inner".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: vec![request("Deep")],
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let folder = Folder {
        id: Id::new(),
        name: "Auth".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: vec![request("Login"), request("Logout"), Item::Folder(inner)],
        description: String::new(),
        variables: vec![row("f", true)],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let folder_id = folder.id;
    let health = request("Health");
    let health_id = match &health {
        Item::Request(r) => r.id,
        Item::Folder(_) => unreachable!(),
    };
    let collection = Collection {
        id: Id::new(),
        name: "Api".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: vec![Item::Folder(folder), health],
        description: String::new(),
        variables: vec![row("c", true)],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let dev = Environment {
        id: Id::new(),
        name: "Dev".into(),
        variables: vec![row("token", false)],
        color: None,
        extra: Extra::new(),
    };
    let prod = Environment {
        id: Id::new(),
        name: "Production".into(),
        variables: vec![row("token", true)],
        color: Some(EnvColor::Red),
        extra: Extra::new(),
    };
    let ids = Ids {
        request: health_id,
        collection: collection.id,
        folder: folder_id,
        dev: dev.id,
        prod: prod.id,
    };
    let ws = Workspace {
        id: Id::new(),
        name: name.into(),
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        default_env: None,
        collections: vec![collection],
        examples: Default::default(),
        variables: vec![row("g", true)],
        environments: vec![dev, prod],
        extra: Extra::new(),
    };
    (ws, ids)
}

/// A bin recording each call; moves the paths away, or fails touching nothing.
struct Bin {
    calls: Mutex<Vec<Vec<PathBuf>>>,
    fail: bool,
    store: TempDir,
}

impl Bin {
    fn new(fail: bool) -> Arc<Bin> {
        Arc::new(Bin {
            calls: Mutex::default(),
            fail,
            store: tempfile::tempdir().unwrap(),
        })
    }

    fn calls(&self) -> Vec<Vec<PathBuf>> {
        self.calls.lock().unwrap().clone()
    }
}

impl TrashBin for Bin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        self.calls.lock().unwrap().push(paths.to_vec());
        if self.fail {
            return Err(io::Error::other("no trash"));
        }
        for (i, p) in paths.iter().enumerate() {
            fs::rename(p, self.store.path().join(i.to_string()))?;
        }
        Ok(())
    }
}

/// A memory store (a keychain) that turns unreachable on demand, and whose `delete`
/// fails from call number `fail_at` (1-based) on.
#[derive(Default)]
struct Faulty {
    inner: MemoryStore,
    down: AtomicBool,
    deletes: AtomicUsize,
    fail_at: usize,
}

impl Faulty {
    fn check(&self) -> Result<(), SecretError> {
        if self.down.load(Ordering::Relaxed) {
            return Err(SecretError::Unavailable);
        }
        Ok(())
    }
}

impl SecretStore for Faulty {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.check()?;
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.check()?;
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.check()?;
        let n = self.deletes.fetch_add(1, Ordering::Relaxed) + 1;
        if self.fail_at != 0 && n >= self.fail_at {
            return Err(SecretError::Backend("keychain refused".into()));
        }
        self.inner.delete(key)
    }
}

/// Workspaces under one parent dir, listed in order as the recent workspaces.
struct World {
    parent: TempDir,
    data: TempDir,
    store: Arc<dyn SecretStore>,
    registry: WorkspaceRegistry,
    paths: Vec<PathBuf>,
    /// The engine through which the bin was attached to the shared state.
    _with_bin: Option<Engine>,
}

impl World {
    /// `(dir, workspace)` pairs; `None` leaves the dir absent.
    fn new(list: &[(&str, Option<&Workspace>)], bin: Option<Arc<Bin>>) -> World {
        World::with_store(list, bin, Arc::new(MemoryStore::default()))
    }

    fn with_store(
        list: &[(&str, Option<&Workspace>)],
        bin: Option<Arc<Bin>>,
        store: Arc<dyn SecretStore>,
    ) -> World {
        let parent = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut paths = vec![];
        for (dir, ws) in list {
            let path = parent.path().join(dir);
            if let Some(ws) = ws {
                sendrook_workspace::save(ws, &path, &mut FileIndex::default()).unwrap();
            }
            paths.push(path);
        }
        let recent: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        fs::write(
            data.path().join("settings.json"),
            serde_json::json!({ "recent_workspaces": recent }).to_string(),
        )
        .unwrap();
        let shared = EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store.clone())),
            settings_path: Some(data.path().join("settings.json")),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let with_bin =
            bin.map(|bin| Engine::with_shared(shared.clone()).with_trash(bin as Arc<dyn TrashBin>));
        World {
            parent,
            data,
            store,
            registry: WorkspaceRegistry::new(shared),
            paths,
            _with_bin: with_bin,
        }
    }

    fn path(&self, i: usize) -> &Path {
        &self.paths[i]
    }

    fn manifest(&self, i: usize) -> String {
        fs::read_to_string(self.path(i).join("sendrook.yaml")).unwrap()
    }

    /// Names of the listed entries, in order.
    fn names(&self) -> Vec<String> {
        self.registry.list().into_iter().map(|e| e.name).collect()
    }

    /// `recent_workspaces` as stored in the settings file.
    fn stored_recent(&self) -> Vec<String> {
        let text = fs::read_to_string(self.data.path().join("settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        v["recent_workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned())
            .collect()
    }

    /// Store keys of every secret row of `ws`, and the cookie jar path (written).
    fn seed(&self, ws: &Workspace, ids: &Ids) -> (Vec<String>, PathBuf) {
        let keys: Vec<String> = [
            (SecretScope::Globals, "g"),
            (SecretScope::Collection { id: ids.collection }, "c"),
            (SecretScope::Folder { id: ids.folder }, "f"),
            (SecretScope::Environment { id: ids.prod }, "token"),
        ]
        .iter()
        .map(|(scope, key)| secret_key(&ws.id, scope, key))
        .collect();
        for k in &keys {
            self.store.set(k, "v").unwrap();
        }
        let jar = self
            .data
            .path()
            .join("cookies")
            .join(format!("{}.json", ws.id));
        fs::create_dir_all(jar.parent().unwrap()).unwrap();
        fs::write(&jar, "[]").unwrap();
        (keys, jar)
    }
}

/// Same location: canonical paths, or (gone from disk) canonical parent + name.
fn same(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| {
        dunce::canonicalize(p).unwrap_or_else(|_| {
            match (
                p.parent().and_then(|d| dunce::canonicalize(d).ok()),
                p.file_name(),
            ) {
                (Some(d), Some(n)) => d.join(n),
                _ => p.to_path_buf(),
            }
        })
    };
    canon(a) == canon(b)
}

/// `recent` (stored strings) names the same locations as `paths`, in order.
fn same_list(recent: &[String], paths: &[&Path]) -> bool {
    recent.len() == paths.len() && recent.iter().zip(paths).all(|(r, p)| same(Path::new(r), p))
}

/// Every file under `dir` but `.sendrook/`, with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            if rel.starts_with(".sendrook") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e.code().to_owned(),
    }
}

// ---------------------------------------------------------------- default_env

#[tokio::test]
async fn sendrook_yaml_without_default_env_round_trips_byte_for_byte() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = w.manifest(0);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    engine
        .set_settings(SettingsTarget::Workspace, RequestSettings::default())
        .await
        .unwrap();
    assert_eq!(w.manifest(0), before);
    assert!(!before.contains("default_env"));
}

#[tokio::test]
async fn default_env_becomes_active_when_local_yaml_has_none() {
    let (mut ws, ids) = fixture("Shop");
    ws.default_env = Some(ids.prod);
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, Some(ids.prod));
}

#[tokio::test]
async fn active_env_in_local_yaml_wins_over_default_env() {
    let (mut ws, ids) = fixture("Shop");
    ws.default_env = Some(ids.prod);
    let w = World::new(&[("shop", Some(&ws))], None);
    fs::create_dir_all(w.path(0).join(".sendrook")).unwrap();
    fs::write(
        w.path(0).join(".sendrook/local.yaml"),
        format!("active_env: {}\n", ids.dev),
    )
    .unwrap();
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, Some(ids.dev));
}

#[tokio::test]
async fn default_env_of_a_missing_environment_leaves_none_active() {
    let (mut ws, _) = fixture("Shop");
    ws.default_env = Some(Id::new());
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, None);
}

// ---------------------------------------------------------------- list / info

#[tokio::test]
async fn list_follows_recent_order_with_names_missing_and_open() {
    let (a, _) = fixture("Alpha");
    let (b, _) = fixture("Beta");
    let w = World::new(
        &[
            ("a-dir", Some(&a)),
            ("gone", None),
            ("b-dir", Some(&b)),
            ("bare", None),
        ],
        None,
    );
    fs::create_dir_all(w.path(3)).unwrap();
    let (live, _) = w.registry.open(w.path(2)).await.unwrap();

    let list = w.registry.list();
    let got: Vec<(String, bool, bool)> = list
        .into_iter()
        .map(|e| (e.name, e.missing, e.open))
        .collect();
    assert_eq!(
        got,
        vec![
            ("Alpha".into(), false, false),
            ("gone".into(), true, false),
            ("Beta".into(), false, true),
            ("bare".into(), true, false),
        ]
    );
    assert!(w.registry.is_live(w.path(2)));
    drop(live);
    assert!(!w.registry.is_live(w.path(2)));
    assert!(!w.registry.list()[2].open);
}

#[tokio::test]
async fn info_reports_format_requests_environments_and_settings() {
    let (mut ws, ids) = fixture("Shop");
    ws.default_env = Some(ids.dev);
    ws.settings.timeout_ms = Some(4321);
    let w = World::new(&[("shop", Some(&ws))], None);

    let info = w.registry.info(w.path(0)).await.unwrap();

    assert_eq!(info.name, "Shop");
    assert_eq!(info.format_version, sendrook_model::CURRENT_FORMAT_VERSION);
    assert_eq!(info.request_count, 4);
    let envs: Vec<(Id, String, Option<EnvColor>)> = info
        .environments
        .into_iter()
        .map(|e| (e.id, e.name, e.color))
        .collect();
    assert!(envs.contains(&(ids.dev, "Dev".into(), None)));
    assert!(envs.contains(&(ids.prod, "Production".into(), Some(EnvColor::Red))));
    assert_eq!(info.default_env, Some(ids.dev));
    assert_eq!(info.settings.timeout_ms, Some(4321));
    assert!(!info.open);
    assert!(!w.registry.is_live(w.path(0)));
}

#[tokio::test]
async fn info_of_a_missing_folder_is_not_found() {
    let w = World::new(&[("gone", None)], None);
    assert_eq!(
        code(w.registry.info(w.path(0)).await),
        "workspace.not_found"
    );
}

// ---------------------------------------------------------------- rename

#[tokio::test]
async fn rename_trims_and_changes_only_the_name_key() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let manifest = w.path(0).join("sendrook.yaml");
    fs::write(&manifest, format!("{}x_future: 1\n", w.manifest(0))).unwrap();
    let original = w.manifest(0);
    let before = files(w.path(0));

    let info = w.registry.rename(w.path(0), "  Shop 2 ").await.unwrap();

    assert_eq!(info.name, "Shop 2");
    let after = files(w.path(0));
    let changed: Vec<&PathBuf> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert_eq!(changed, vec![&PathBuf::from("sendrook.yaml")]);
    let now = w.manifest(0);
    assert!(now.lines().any(|l| l == "name: Shop 2"), "{now}");
    for line in original.lines().filter(|l| !l.starts_with("name:")) {
        assert!(now.lines().any(|l| l == line), "{line:?} lost:\n{now}");
    }
}

#[tokio::test]
async fn rename_of_an_open_workspace_uses_its_live_engine() {
    let (ws, ids) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    let mut events = engine.subscribe();
    engine
        .edit_request(ids.request, RequestEdit::Url("http://127.0.0.1:9/x".into()))
        .await
        .unwrap();

    let info = w.registry.rename(w.path(0), "Renamed").await.unwrap();

    assert!(info.open);
    assert_eq!(engine.tree().await.unwrap().name, "Renamed");
    assert!(w.manifest(0).contains("name: Renamed"));
    assert!(w.registry.is_live(w.path(0)));
    // Give the watcher time to see the write: it is the engine's own, so no conflict.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    while let Ok(event) = events.try_recv() {
        assert!(event.conflicts.is_empty(), "{:?}", event.conflicts);
    }
    let draft = engine.request(ids.request).await.unwrap();
    assert!(draft.dirty);
    assert_eq!(draft.conflict, None);
}

#[tokio::test]
async fn blank_name_is_invalid_and_writes_nothing() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = files(w.path(0));
    assert_eq!(
        code(w.registry.rename(w.path(0), " \t ").await),
        "workspace.invalid_name"
    );
    assert_eq!(files(w.path(0)), before);
}

// ---------------------------------------------------------------- move

#[tokio::test]
async fn move_renames_the_folder_in_place_in_recent_and_keeps_secrets() {
    let (a, _) = fixture("A");
    let (ws, ids) = fixture("Shop");
    let (c, _) = fixture("C");
    let w = World::new(
        &[("a", Some(&a)), ("shop", Some(&ws)), ("c", Some(&c))],
        None,
    );
    let key = secret_key(&ws.id, &SecretScope::Environment { id: ids.prod }, "token");
    w.store.set(&key, "kept").unwrap();
    let to = w.parent.path().join("elsewhere").join("shop");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    let before = files(w.path(1));

    let info = w.registry.move_to(w.path(1), &to).await.unwrap();

    assert_eq!(info.name, "Shop");
    assert!(!info.open);
    assert!(!w.registry.is_live(&to));
    assert!(!w.registry.is_live(w.path(1)));
    assert!(!w.path(1).exists());
    assert_eq!(files(&to), before);
    assert!(same_list(
        &w.stored_recent(),
        &[w.path(0), to.as_path(), w.path(2)]
    ));
    let list = w.registry.list();
    assert_eq!(w.names(), vec!["A", "Shop", "C"]);
    assert!(!list[1].missing);
    assert!(list.iter().all(|e| !e.open));
    // Keyed by the workspace id, which moved with the folder.
    let moved: Workspace = sendrook_workspace::open(&to).unwrap().workspace;
    assert_eq!(moved.id, ws.id);
    assert_eq!(w.store.get(&key).unwrap().as_deref(), Some("kept"));
}

#[tokio::test]
async fn move_failures_change_nothing() {
    let (ws, _) = fixture("Shop");
    let (other, _) = fixture("Other");
    let w = World::new(&[("shop", Some(&ws)), ("other", Some(&other))], None);
    let snapshot = |w: &World| {
        (
            files(w.path(0)),
            files(w.path(1)),
            w.stored_recent(),
            w.names(),
        )
    };
    let before = snapshot(&w);

    assert_eq!(
        code(w.registry.move_to(w.path(0), w.path(1)).await),
        "workspace.move_target_exists"
    );
    assert_eq!(snapshot(&w), before);

    // The target's parent is a regular file: the rename itself fails.
    let file = w.parent.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let nowhere = file.join("shop");
    assert_eq!(
        code(w.registry.move_to(w.path(0), &nowhere).await),
        "workspace.io"
    );
    assert!(!nowhere.exists());
    assert_eq!(snapshot(&w), before);

    // Open in a window: the same failures change nothing and the session stays put.
    let (live, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(
        code(w.registry.move_to(w.path(0), w.path(1)).await),
        "workspace.move_target_exists"
    );
    assert_eq!(
        code(w.registry.move_to(w.path(0), &nowhere).await),
        "workspace.io"
    );
    assert!(!nowhere.exists());
    assert_eq!(snapshot(&w), before);
    assert!(same(Path::new(&live.tree().await.unwrap().root), w.path(0)));
    assert!(w.registry.is_live(w.path(0)));
}

#[tokio::test]
async fn move_of_an_open_workspace_takes_its_session_along() {
    let (ws, ids) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (live, _) = w.registry.open(w.path(0)).await.unwrap();
    let url = "https://moved.test/edited".to_owned();
    live.edit_request(ids.request, RequestEdit::Url(url.clone()))
        .await
        .unwrap();
    let before = files(w.path(0));
    let mut events = live.subscribe();
    let to = w.parent.path().join("moved");

    let info = w.registry.move_to(w.path(0), &to).await.unwrap();

    assert!(same(Path::new(&info.path), &to));
    assert!(!w.path(0).exists());
    assert_eq!(files(&to), before, "the folder moved as it was");
    assert!(
        w.registry.is_live(&to),
        "the open engine is keyed by the new folder"
    );
    assert!(!w.registry.is_live(w.path(0)));
    assert!(same_list(&w.stored_recent(), &[to.as_path()]));
    // Same engine: the tree is the new folder's and the unsaved edit is still there.
    let (again, _) = w.registry.open(&to).await.unwrap();
    assert!(Arc::ptr_eq(&again, &live));
    assert!(same(Path::new(&live.tree().await.unwrap().root), &to));
    let draft = live.request(ids.request).await.unwrap();
    assert!(draft.dirty);
    assert_eq!(draft.request.url, url);
    let event = events.try_recv().expect("windows hear the new tree");
    assert!(same(Path::new(&event.tree.root), &to));
    // Saving writes into the new folder.
    live.save_request(ids.request).await.unwrap();
    assert_ne!(files(&to), before);
    assert!(!w.path(0).exists());
}

// ---------------------------------------------------------------- default env / defaults

#[tokio::test]
async fn set_default_env_writes_then_removes_the_key() {
    let (ws, ids) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);

    let info = w
        .registry
        .set_default_env(w.path(0), Some(ids.prod))
        .await
        .unwrap();
    assert_eq!(info.default_env, Some(ids.prod));
    assert!(
        w.manifest(0)
            .lines()
            .any(|l| l == format!("default_env: {}", ids.prod))
    );

    let info = w.registry.set_default_env(w.path(0), None).await.unwrap();
    assert_eq!(info.default_env, None);
    assert!(!w.manifest(0).contains("default_env"));
}

#[tokio::test]
async fn set_default_env_to_a_foreign_id_is_not_found() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = files(w.path(0));
    assert_eq!(
        code(w.registry.set_default_env(w.path(0), Some(Id::new())).await),
        "engine.not_found"
    );
    assert_eq!(files(w.path(0)), before);
}

#[tokio::test]
async fn set_defaults_writes_workspace_settings_seen_by_the_open_engine() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    let settings = RequestSettings {
        timeout_ms: Some(2500),
        follow_redirects: Some(false),
        ..RequestSettings::default()
    };

    let info = w
        .registry
        .set_defaults(w.path(0), settings.clone())
        .await
        .unwrap();

    assert_eq!(info.settings, settings);
    assert!(w.manifest(0).contains("timeout_ms: 2500"));
    let explain = engine
        .settings_explain(SettingsTarget::Workspace)
        .await
        .unwrap();
    assert_eq!(explain.effective.timeout_ms, 2500);
    assert!(!explain.effective.follow_redirects);
}

#[tokio::test]
async fn set_defaults_of_a_closed_workspace_writes_the_manifest() {
    let (ws, _) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let settings = RequestSettings {
        timeout_ms: Some(900),
        ..RequestSettings::default()
    };
    w.registry
        .set_defaults(w.path(0), settings.clone())
        .await
        .unwrap();
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    let explain = engine
        .settings_explain(SettingsTarget::Workspace)
        .await
        .unwrap();
    assert_eq!(explain.effective.timeout_ms, 900);
}

// ---------------------------------------------------------------- forget / relocate

#[tokio::test]
async fn forget_drops_the_entry_only() {
    let (a, _) = fixture("A");
    let (b, _) = fixture("B");
    let w = World::new(&[("a", Some(&a)), ("b", Some(&b))], None);
    let before = files(w.path(0));

    w.registry.forget(w.path(0)).unwrap();

    assert_eq!(w.stored_recent(), vec![w.path(1).display().to_string()]);
    assert_eq!(w.names(), vec!["B"]);
    assert_eq!(files(w.path(0)), before);
}

#[tokio::test]
async fn relocate_replaces_the_entry_in_place() {
    let (a, _) = fixture("A");
    let (found, _) = fixture("Found");
    let (c, _) = fixture("C");
    let w = World::new(&[("a", Some(&a)), ("lost", None), ("c", Some(&c))], None);
    let new = w.parent.path().join("found-here");
    sendrook_workspace::save(&found, &new, &mut FileIndex::default()).unwrap();

    let entry = w.registry.relocate(w.path(1), &new).await.unwrap();

    assert_eq!(entry.name, "Found");
    assert!(!entry.missing);
    assert!(!entry.open);
    assert!(same_list(
        &w.stored_recent(),
        &[w.path(0), new.as_path(), w.path(2)]
    ));
    assert_eq!(w.names(), vec!["A", "Found", "C"]);
}

#[tokio::test]
async fn relocate_to_a_folder_without_a_workspace_is_not_found() {
    let (a, _) = fixture("A");
    let w = World::new(&[("a", Some(&a)), ("lost", None)], None);
    let empty = w.parent.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let before = (w.names(), w.stored_recent());
    assert_eq!(
        code(w.registry.relocate(w.path(1), &empty).await),
        "workspace.not_found"
    );
    assert_eq!((w.names(), w.stored_recent()), before);
}

// ---------------------------------------------------------------- trash

#[tokio::test]
async fn trash_bins_the_root_and_clears_secrets_cookies_and_recent() {
    let (ws, ids) = fixture("Shop");
    let (b, _) = fixture("B");
    let bin = Bin::new(false);
    let w = World::new(&[("shop", Some(&ws)), ("b", Some(&b))], Some(bin.clone()));
    let (keys, jar) = w.seed(&ws, &ids);
    let foreign = secret_key(&Id::new(), &SecretScope::Globals, "g");
    w.store.set(&foreign, "other").unwrap();

    w.registry.trash(w.path(0)).await.unwrap();

    let calls = bin.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].len(), 1, "{calls:?}");
    assert!(same(&calls[0][0], w.path(0)), "{calls:?}");
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap(), None, "{k}");
    }
    assert_eq!(w.store.get(&foreign).unwrap().as_deref(), Some("other"));
    assert!(!jar.exists());
    assert_eq!(w.stored_recent(), vec![w.path(1).display().to_string()]);
    assert_eq!(w.names(), vec!["B"]);
}

#[tokio::test]
async fn failing_bin_is_trash_unavailable_and_keeps_everything() {
    let (ws, ids) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], Some(Bin::new(true)));
    let (keys, jar) = w.seed(&ws, &ids);
    let before = (files(w.path(0)), w.stored_recent());

    let err = w.registry.trash(w.path(0)).await.expect_err("bin fails");

    assert_eq!(err.code(), "workspace.trash_unavailable");
    assert!(err.args().contains_key("path"), "{:?}", err.args());
    assert_eq!((files(w.path(0)), w.stored_recent()), before);
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"));
    }
    assert!(jar.exists());
}

#[tokio::test]
async fn trash_without_a_bin_is_unavailable() {
    let (ws, ids) = fixture("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (keys, jar) = w.seed(&ws, &ids);
    let before = files(w.path(0));
    assert_eq!(
        code(w.registry.trash(w.path(0)).await),
        "workspace.trash_unavailable"
    );
    assert_eq!(files(w.path(0)), before);
    assert_eq!(w.store.get(&keys[0]).unwrap().as_deref(), Some("v"));
    assert!(jar.exists());
    assert_eq!(w.stored_recent().len(), 1);
}

#[tokio::test]
async fn trash_keeps_secrets_and_cookies_another_checkout_of_the_same_workspace_uses() {
    let (ws, ids) = fixture("Shop");
    let bin = Bin::new(false);
    // Two checkouts of one repository: same workspace id, so same secrets and jar.
    let w = World::new(
        &[("shop", Some(&ws)), ("clone", Some(&ws))],
        Some(bin.clone()),
    );
    let (keys, jar) = w.seed(&ws, &ids);

    w.registry.trash(w.path(0)).await.unwrap();

    assert_eq!(bin.calls().len(), 1);
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"), "{k}");
    }
    assert!(jar.exists());
    assert_eq!(w.stored_recent(), vec![w.path(1).display().to_string()]);
}

#[tokio::test]
async fn trash_with_only_a_locked_age_file_has_no_secret_to_delete_and_still_bins() {
    let (ws, _) = fixture("Shop");
    let bin = Bin::new(false);
    // No keychain at all: every secret is in the locked age file, which goes to the
    // bin with the folder.
    let age = tempfile::tempdir().unwrap();
    let store = Arc::new(FallbackStore::new(
        Arc::new(UnavailableStore),
        age.path().join("secrets.age"),
    ));
    let w = World::with_store(&[("shop", Some(&ws))], Some(bin.clone()), store);
    let jar = w
        .data
        .path()
        .join("cookies")
        .join(format!("{}.json", ws.id));
    fs::create_dir_all(jar.parent().unwrap()).unwrap();
    fs::write(&jar, "[]").unwrap();

    w.registry.trash(w.path(0)).await.unwrap();

    assert_eq!(bin.calls().len(), 1);
    assert!(!w.path(0).exists());
    assert!(!jar.exists());
    assert!(w.stored_recent().is_empty());
}

#[tokio::test]
async fn trash_while_the_keychain_is_unreachable_changes_nothing() {
    let (ws, ids) = fixture("Shop");
    let bin = Bin::new(false);
    let keychain = Arc::new(Faulty::default());
    let age = tempfile::tempdir().unwrap();
    let store = Arc::new(FallbackStore::new(
        keychain.clone(),
        age.path().join("secrets.age"),
    ));
    let w = World::with_store(&[("shop", Some(&ws))], Some(bin.clone()), store);
    let (keys, jar) = w.seed(&ws, &ids);
    let before = (files(w.path(0)), w.stored_recent());
    // The secrets are in the keychain, which is out of reach for now (the age file
    // fallback is locked): binning the folder would leave them behind for good.
    keychain.down.store(true, Ordering::Relaxed);

    assert_eq!(code(w.registry.trash(w.path(0)).await), "secret.locked");

    assert!(bin.calls().is_empty());
    assert_eq!((files(w.path(0)), w.stored_recent()), before);
    assert!(jar.exists());
    keychain.down.store(false, Ordering::Relaxed);
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"), "{k}");
    }
}

#[tokio::test]
async fn trash_whose_secret_delete_fails_changes_nothing() {
    let (ws, ids) = fixture("Shop");
    let bin = Bin::new(false);
    let store = Arc::new(Faulty {
        fail_at: 2,
        ..Faulty::default()
    });
    let w = World::with_store(&[("shop", Some(&ws))], Some(bin.clone()), store);
    let (keys, jar) = w.seed(&ws, &ids);
    let before = (files(w.path(0)), w.stored_recent());

    assert_eq!(code(w.registry.trash(w.path(0)).await), "secret.backend");

    assert!(bin.calls().is_empty());
    assert_eq!((files(w.path(0)), w.stored_recent()), before);
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"), "{k}");
    }
    assert!(jar.exists());
}

#[tokio::test]
async fn trash_of_an_open_workspace_is_in_use() {
    let (ws, ids) = fixture("Shop");
    let bin = Bin::new(false);
    let w = World::new(&[("shop", Some(&ws))], Some(bin.clone()));
    let (keys, jar) = w.seed(&ws, &ids);
    let (_live, _) = w.registry.open(w.path(0)).await.unwrap();

    assert_eq!(code(w.registry.trash(w.path(0)).await), "workspace.in_use");
    assert!(bin.calls().is_empty());
    assert!(w.path(0).join("sendrook.yaml").is_file());
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"));
    }
    assert!(jar.exists());
    assert_eq!(w.stored_recent().len(), 1);
}
