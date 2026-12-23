//! Deletes hand the files they drop to the `TrashBin` port once the new state is on
//! disk; Undo writes them back from the model. A failing bin falls back to a plain
//! delete with warning `workspace.trash_unavailable`; an engine without a bin deletes
//! directly. Every bin here is a fake: the OS Trash is never touched (moving files to
//! the real Trash, and the app attaching `OsTrash` at startup, are checked by hand and
//! by the app's own tests). Local servers only (127.0.0.1:0).
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    Diagnostic, EnvColor, Extra, Id, NewItem, ParentRef, RequestEdit, ResponseRef, TreeNode,
    Variable, WorkspaceTemplate,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_workspace::TrashBin;
use tempfile::TempDir;

const TRASH_UNAVAILABLE: &str = "workspace.trash_unavailable";
const UNDO_EXPIRED: &str = "engine.undo_expired";

// ---------------------------------------------------------------- fake bin

/// What the fake does when called.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Moves every path into its own store, like a real Trash.
    Keep,
    /// Fails without touching anything.
    Fail,
    /// Moves the first path it gets, then turns the next one into a directory (so it
    /// can no longer be deleted as a file) and fails, whether the paths come in one
    /// call or several.
    Partial,
}

/// A `TrashBin` double recording every call; `probe`, when set, is the file whose
/// text is captured at call time.
struct FakeBin {
    calls: Mutex<Vec<Vec<PathBuf>>>,
    mode: Mutex<Mode>,
    probe: Mutex<Option<PathBuf>>,
    probed: Mutex<Vec<String>>,
    used: AtomicBool,
    moved: Mutex<usize>,
    store: TempDir,
}

impl FakeBin {
    fn new(mode: Mode) -> Arc<FakeBin> {
        Arc::new(FakeBin {
            calls: Mutex::default(),
            mode: Mutex::new(mode),
            probe: Mutex::default(),
            probed: Mutex::default(),
            used: AtomicBool::new(false),
            moved: Mutex::new(0),
            store: tempfile::tempdir().unwrap(),
        })
    }

    fn calls(&self) -> Vec<Vec<PathBuf>> {
        self.calls.lock().unwrap().clone()
    }

    fn received(&self) -> Vec<PathBuf> {
        self.calls().into_iter().flatten().collect()
    }

    /// One file name per path: no separator and no character Windows refuses in a
    /// name (a canonical path there starts with `\\?\`).
    fn slot(&self, path: &Path) -> PathBuf {
        let name = path
            .to_string_lossy()
            .replace(['/', '\\', ':', '?', '*', '"', '<', '>', '|'], "_");
        self.store.path().join(name)
    }
}

impl TrashBin for FakeBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        self.used.store(true, Ordering::SeqCst);
        if let Some(p) = self.probe.lock().unwrap().clone() {
            self.probed
                .lock()
                .unwrap()
                .push(fs::read_to_string(p).unwrap_or_default());
        }
        self.calls.lock().unwrap().push(paths.to_vec());
        match *self.mode.lock().unwrap() {
            Mode::Fail => Err(io::Error::other("trash unavailable")),
            Mode::Keep => {
                for p in paths {
                    fs::rename(p, self.slot(p))?;
                }
                Ok(())
            }
            Mode::Partial => {
                let mut moved = self.moved.lock().unwrap();
                for p in paths {
                    fs::rename(p, self.slot(p))?;
                    *moved += 1;
                    if *moved > 1 {
                        fs::create_dir(p)?;
                        return Err(io::Error::other("trash gave up half way"));
                    }
                }
                Ok(())
            }
        }
    }
}

// ---------------------------------------------------------------- fixture

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// Workspace `W` built through the engine: `Shop` → `Auth` → `Login`, `Đăng nhập`;
/// `Users` → `List users` (GET `<base>/users`); environments `Dev` and `Production`
/// (`red`, variable `token`).
struct Fx {
    dir: TempDir,
    _data: TempDir,
    shared: Arc<EngineShared>,
    engine: Engine,
    auth: Id,
    login: Id,
    dang_nhap: Id,
    list: Id,
    dev: Id,
    prod: Id,
}

impl Fx {
    async fn new(bin: Option<Arc<FakeBin>>, base: &str) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let shared = EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            settings_path: Some(data.path().join("settings.json")),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let mut engine = Engine::with_shared(shared.clone());
        if let Some(bin) = bin {
            engine = engine.with_trash(bin as Arc<dyn TrashBin>);
        }
        engine
            .create_workspace(dir.path(), "W", WorkspaceTemplate::Empty)
            .await
            .unwrap();
        let item = |parent, kind, name: &'static str| {
            let e = &engine;
            async move { e.create_item(parent, kind, name, None).await.unwrap().0 }
        };
        let shop = item(ParentRef::Workspace, NewItem::Collection, "Shop").await;
        let auth = item(ParentRef::Collection(shop), NewItem::Folder, "Auth").await;
        let login = item(ParentRef::Folder(auth), NewItem::Request, "Login").await;
        let dang_nhap = item(ParentRef::Folder(auth), NewItem::Request, "Đăng nhập").await;
        let users = item(ParentRef::Collection(shop), NewItem::Folder, "Users").await;
        let list = item(ParentRef::Folder(users), NewItem::Request, "List users").await;
        engine
            .edit_request(list, RequestEdit::Url(format!("{base}/users")))
            .await
            .unwrap();
        engine.save_request(list).await.unwrap();

        let rev = engine.environments().await.unwrap().revision;
        engine.create_environment("Dev".into(), rev).await.unwrap();
        let rev = engine.environments().await.unwrap().revision;
        let snap = engine
            .create_environment("Production".into(), rev)
            .await
            .unwrap();
        let find = |name: &str| {
            snap.environments
                .iter()
                .find(|e| e.name == name)
                .unwrap()
                .clone()
        };
        let (mut dev, mut prod) = (find("Dev"), find("Production"));
        dev.variables = vec![var("token", "dev-token")];
        prod.variables = vec![var("token", "prod-token"), var("region", "eu")];
        prod.color = Some(EnvColor::Red);
        let (dev_id, prod_id) = (dev.id, prod.id);
        engine.save_environment(dev, snap.revision).await.unwrap();
        let rev = engine.environments().await.unwrap().revision;
        engine.save_environment(prod, rev).await.unwrap();

        Fx {
            dir,
            _data: data,
            shared,
            engine,
            auth,
            login,
            dang_nhap,
            list,
            dev: dev_id,
            prod: prod_id,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn file(&self, id: Id) -> PathBuf {
        self.engine.item_file(id).unwrap()
    }

    /// Environment files (`environments/*.env.yaml`, relative) with their bytes.
    fn env_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = files(self.root());
        out.retain(|rel, _| rel.starts_with("environments/") && rel.ends_with(".env.yaml"));
        out
    }

    async fn revision(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    /// Sends `List users` once and saves the response as example `name`; returns its
    /// id and the files the save added (the example's own files).
    async fn save_example(&self, name: &str) -> (Id, Vec<PathBuf>) {
        let before = files(self.root());
        let view = self
            .engine
            .send_for_tab(
                &Id::new().to_string(),
                self.list,
                Default::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap_or_else(|e| panic!("send: {}", e.code()))
            .expect("not cancelled");
        let id = self
            .engine
            .example_save(
                self.list,
                ResponseRef::Snapshot {
                    id: view.snapshot_id,
                },
                name.into(),
                false,
            )
            .await
            .unwrap()
            .summary
            .id;
        let added = files(self.root())
            .into_keys()
            .filter(|k| !before.contains_key(k))
            .map(|k| self.root().join(k))
            .collect();
        (id, added)
    }
}

/// Serves a `200 OK` JSON `body` to every connection; returns the base URL.
fn serve_json(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    base
}

const NO_SERVER: &str = "http://127.0.0.1:9";

// ---------------------------------------------------------------- helpers

/// Every file under `dir` (relative, `/`-separated) with its bytes; `.sendrook/` excluded.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(rel.replace('\\', "/"), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out.retain(|rel, _| !rel.starts_with(".sendrook"));
    out
}

/// Same file whatever symlinks (`/private` on macOS) the two spellings take.
fn same_path(a: &Path, b: &Path) -> bool {
    // Canonical form of the nearest existing ancestor, then the rest as is.
    fn canon(p: &Path) -> PathBuf {
        let mut rest = vec![];
        let mut at = p;
        loop {
            if let Ok(c) = dunce::canonicalize(at) {
                return rest.iter().rev().fold(c, |acc: PathBuf, n| acc.join(n));
            }
            match (at.parent(), at.file_name()) {
                (Some(d), Some(n)) => {
                    rest.push(n.to_os_string());
                    at = d;
                }
                _ => return p.to_path_buf(),
            }
        }
    }
    canon(a) == canon(b)
}

fn contains(list: &[PathBuf], path: &Path) -> bool {
    list.iter().any(|p| same_path(p, path))
}

fn codes(warnings: &[Diagnostic]) -> Vec<&str> {
    warnings.iter().map(|d| d.code.as_str()).collect()
}

fn err_code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_string(),
    }
}

fn has_node(nodes: &[TreeNode], id: Id) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id || has_node(&n.children, id))
}

// ---------------------------------------------------------------- deletes of items

#[tokio::test]
async fn deleting_a_request_trashes_its_file_after_the_new_state_is_written() {
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let login = fx.file(fx.login);
    let parent_meta = fx.file(fx.auth);
    let old_meta = fs::read_to_string(&parent_meta).unwrap();
    *bin.probe.lock().unwrap() = Some(parent_meta.clone());

    let receipt = fx.engine.delete_items(&[fx.login]).await.unwrap();

    let received = bin.received();
    assert!(!received.is_empty(), "bin never called");
    for r in &received {
        assert!(r.is_absolute(), "{r:?}");
        assert!(same_path(r, &login), "only the request file: {received:?}");
    }
    // The parent's new child order was already on disk when the bin ran.
    let seen = bin.probed.lock().unwrap()[0].clone();
    assert_ne!(
        seen, old_meta,
        "parent meta not rewritten before the bin ran"
    );
    assert_eq!(seen, fs::read_to_string(&parent_meta).unwrap());
    assert!(!login.exists());
    assert!(!has_node(&receipt.tree.nodes, fx.login));
    assert!(
        receipt.warnings.is_empty(),
        "{:?}",
        codes(&receipt.warnings)
    );
}

#[tokio::test]
async fn deleting_a_folder_trashes_its_meta_its_requests_and_their_examples() {
    let base = serve_json(r#"{"users":[]}"#);
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), &base).await;
    let (_, example_files) = fx.save_example("ok").await;
    let users = fx
        .engine
        .tree()
        .await
        .unwrap()
        .nodes
        .iter()
        .flat_map(|c| c.children.iter())
        .find(|n| n.children.iter().any(|r| r.id == fx.list))
        .unwrap()
        .id;
    let known: Vec<PathBuf> = vec![fx.file(users), fx.file(fx.list)];
    let others: Vec<PathBuf> = [fx.auth, fx.login, fx.dang_nhap]
        .into_iter()
        .map(|id| fx.file(id))
        .chain(fx.env_files().into_keys().map(|k| fx.root().join(k)))
        .collect();

    fx.engine.delete_items(&[users]).await.unwrap();

    let received = bin.received();
    for f in &known {
        assert!(contains(&received, f), "{f:?} not trashed: {received:?}");
        assert!(!f.exists());
    }
    assert!(
        example_files.iter().any(|f| contains(&received, f)),
        "example not trashed: {received:?}"
    );
    for f in &example_files {
        assert!(!f.exists(), "{f:?} still on disk");
    }
    for r in &received {
        assert!(!r.exists(), "{r:?} still on disk");
    }
    for f in &others {
        assert!(!contains(&received, f), "{f:?} is not Users': {received:?}");
        assert!(f.is_file(), "{f:?} gone");
    }
}

#[tokio::test]
async fn restore_deleted_writes_the_request_back_byte_for_byte_with_the_parent_order() {
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let before = files(fx.root());
    let receipt = fx.engine.delete_items(&[fx.login]).await.unwrap();
    assert_ne!(files(fx.root()), before);

    let tree = fx.engine.restore_deleted(receipt.undo).await.unwrap();

    assert!(has_node(&tree.nodes, fx.login));
    assert_eq!(
        files(fx.root()),
        before,
        "request file or parent order differs"
    );
}

// ---------------------------------------------------------------- environments

#[tokio::test]
async fn deleting_the_active_environment_trashes_its_file_and_restore_reactivates_it() {
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    fx.engine.select_environment(Some(fx.prod)).await.unwrap();
    let envs = fx.env_files();
    let before = fx.engine.environments().await.unwrap();
    let prod = before
        .environments
        .iter()
        .find(|e| e.id == fx.prod)
        .unwrap()
        .clone();

    let receipt = fx
        .engine
        .delete_environment(fx.prod, before.revision)
        .await
        .unwrap();

    assert!(
        !receipt
            .snapshot
            .environments
            .iter()
            .any(|e| e.id == fx.prod)
    );
    assert_eq!(receipt.snapshot.active, None);
    let after = fx.env_files();
    let gone: Vec<PathBuf> = envs
        .keys()
        .filter(|k| !after.contains_key(*k))
        .map(|k| fx.root().join(k))
        .collect();
    assert_eq!(gone.len(), 1, "only Production's file goes: {gone:?}");
    assert!(contains(&bin.received(), &gone[0]), "{:?}", bin.received());

    let snap = fx.engine.restore_environment(receipt.undo).await.unwrap();

    let back = snap
        .environments
        .iter()
        .find(|e| e.id == fx.prod)
        .expect("same id");
    assert_eq!(back.variables, prod.variables);
    assert_eq!(back.color, prod.color);
    assert_eq!(back.name, prod.name);
    assert_eq!(snap.active, Some(fx.prod));
    assert_eq!(
        fx.engine.environments().await.unwrap().active,
        Some(fx.prod)
    );
    assert_eq!(fx.env_files(), envs, "environment file differs after undo");
}

#[tokio::test]
async fn restoring_an_inactive_environment_keeps_the_active_one() {
    let fx = Fx::new(Some(FakeBin::new(Mode::Keep)), NO_SERVER).await;
    fx.engine.select_environment(Some(fx.dev)).await.unwrap();
    let rev = fx.revision().await;
    let receipt = fx.engine.delete_environment(fx.prod, rev).await.unwrap();
    assert_eq!(receipt.snapshot.active, Some(fx.dev));

    let snap = fx.engine.restore_environment(receipt.undo).await.unwrap();

    assert!(snap.environments.iter().any(|e| e.id == fx.prod));
    assert_eq!(snap.active, Some(fx.dev));
}

// ---------------------------------------------------------------- examples

#[tokio::test]
async fn deleting_an_example_trashes_yaml_and_body_and_restore_is_byte_exact() {
    let base = serve_json(r#"{"users":[{"id":1}]}"#);
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), &base).await;
    let (example, mine) = fx.save_example("ok").await;
    assert_eq!(mine.len(), 2, "example + body: {mine:?}");
    let before = files(fx.root());

    let receipt = fx.engine.example_delete(example).await.unwrap();

    let received = bin.received();
    for f in &mine {
        assert!(contains(&received, f), "{f:?} not trashed: {received:?}");
        assert!(!f.exists());
    }
    assert!(fx.engine.example_list(fx.list).await.unwrap().is_empty());

    let summary = fx.engine.restore_example(receipt.undo).await.unwrap();

    assert_eq!(summary.id, example);
    assert_eq!(summary.name, "ok");
    assert_eq!(
        files(fx.root()),
        before,
        "example or body differs after undo"
    );
    assert_eq!(fx.engine.example_list(fx.list).await.unwrap().len(), 1);
}

// ---------------------------------------------------------------- failing bin

#[tokio::test]
async fn a_failing_bin_deletes_for_good_with_a_warning_and_undo_still_restores() {
    let bin = FakeBin::new(Mode::Fail);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let login = fx.file(fx.login);
    let before = files(fx.root());

    let receipt = fx.engine.delete_items(&[fx.login]).await.unwrap();

    assert!(!login.exists(), "deleted for good");
    let warning = receipt
        .warnings
        .iter()
        .find(|w| w.code == TRASH_UNAVAILABLE)
        .unwrap_or_else(|| panic!("no {TRASH_UNAVAILABLE}: {:?}", codes(&receipt.warnings)));
    assert!(warning.args.contains_key("path"), "{:?}", warning.args);
    assert!(!has_node(&receipt.tree.nodes, fx.login));

    fx.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn a_failing_bin_deletes_environments_and_examples_for_good_and_undo_still_restores() {
    let base = serve_json(r#"{"a":1}"#);
    let bin = FakeBin::new(Mode::Fail);
    let fx = Fx::new(Some(bin.clone()), &base).await;
    let envs = fx.env_files();
    let rev = fx.revision().await;

    let env = fx.engine.delete_environment(fx.dev, rev).await.unwrap();

    let after = fx.env_files();
    let gone: Vec<PathBuf> = envs
        .keys()
        .filter(|k| !after.contains_key(*k))
        .map(|k| fx.root().join(k))
        .collect();
    assert_eq!(gone.len(), 1, "only Dev's file goes: {gone:?}");
    assert!(contains(&bin.received(), &gone[0]), "{:?}", bin.received());
    assert!(
        codes(&env.warnings).contains(&TRASH_UNAVAILABLE),
        "{:?}",
        codes(&env.warnings)
    );
    let snap = fx.engine.restore_environment(env.undo).await.unwrap();
    assert!(snap.environments.iter().any(|e| e.id == fx.dev));
    assert_eq!(fx.env_files(), envs);

    let (example, mine) = fx.save_example("ok").await;
    let before = files(fx.root());
    let receipt = fx.engine.example_delete(example).await.unwrap();
    assert!(
        codes(&receipt.warnings).contains(&TRASH_UNAVAILABLE),
        "{:?}",
        codes(&receipt.warnings)
    );
    for f in &mine {
        assert!(!f.exists(), "{f:?} not deleted");
    }
    fx.engine.restore_example(receipt.undo).await.unwrap();
    assert_eq!(files(fx.root()), before);
}

// ---------------------------------------------------------------- undo expiry

#[tokio::test]
async fn an_undo_older_than_twenty_deletes_is_expired() {
    let fx = Fx::new(Some(FakeBin::new(Mode::Keep)), NO_SERVER).await;
    let mut ids = vec![];
    for i in 0..21 {
        let name = format!("R{i}");
        let (id, _) = fx
            .engine
            .create_item(ParentRef::Folder(fx.auth), NewItem::Request, &name, None)
            .await
            .unwrap();
        ids.push(id);
    }
    let first = fx.engine.delete_items(&[ids[0]]).await.unwrap();
    let mut last = first.undo;
    for id in &ids[1..] {
        last = fx.engine.delete_items(&[*id]).await.unwrap().undo;
    }
    // The code a spent undo gets, for comparison.
    fx.engine.restore_deleted(last).await.unwrap();
    let expired = err_code(fx.engine.restore_deleted(last).await);

    assert_eq!(expired, UNDO_EXPIRED);
    assert_eq!(
        err_code(fx.engine.restore_deleted(first.undo).await),
        expired
    );
}

#[tokio::test]
async fn an_undo_of_another_kind_is_expired() {
    let base = serve_json(r#"{"a":1}"#);
    let fx = Fx::new(Some(FakeBin::new(Mode::Keep)), &base).await;
    let items = fx.engine.delete_items(&[fx.dang_nhap]).await.unwrap();
    let rev = fx.revision().await;
    let env = fx.engine.delete_environment(fx.dev, rev).await.unwrap();
    let (example, _) = fx.save_example("ok").await;
    let ex = fx.engine.example_delete(example).await.unwrap();

    let wrong = [
        err_code(fx.engine.restore_environment(items.undo).await),
        err_code(fx.engine.restore_example(env.undo).await),
        err_code(fx.engine.restore_deleted(ex.undo).await),
    ];
    // The right kind still restores; a spent undo gives the expired code.
    fx.engine.restore_deleted(items.undo).await.unwrap();
    let expired = err_code(fx.engine.restore_deleted(items.undo).await);
    assert_eq!(expired, UNDO_EXPIRED);
    assert_eq!(wrong, [expired.clone(), expired.clone(), expired]);
    fx.engine.restore_environment(env.undo).await.unwrap();
    fx.engine.restore_example(ex.undo).await.unwrap();
}

// ---------------------------------------------------------------- dependency

fn cargo() -> Command {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(root);
    cmd
}

#[test]
fn the_trash_crate_is_a_dependency_of_sendrook_workspace_only() {
    let out = cargo()
        .args(["metadata", "--format-version", "1", "--offline"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let names: BTreeMap<&str, &str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let mut dependents = vec![];
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        for dep in node["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null());
            if normal && names[dep["pkg"].as_str().unwrap()] == "trash" {
                dependents.push(names[node["id"].as_str().unwrap()]);
            }
        }
    }
    assert_eq!(dependents, vec!["sendrook-workspace"]);
}

// ---------------------------------------------------------------- unknown files

#[tokio::test]
async fn an_unknown_file_in_a_deleted_folder_stays_and_so_does_its_directory() {
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let folder_dir = fx.file(fx.auth).parent().unwrap().to_path_buf();
    let notes = folder_dir.join("notes.txt");
    fs::write(&notes, b"mine").unwrap();
    let known = [fx.file(fx.auth), fx.file(fx.login), fx.file(fx.dang_nhap)];

    fx.engine.delete_items(&[fx.auth]).await.unwrap();

    assert_eq!(fs::read(&notes).unwrap(), b"mine");
    let received = bin.received();
    for f in known {
        assert!(contains(&received, &f), "{f:?} not trashed: {received:?}");
    }
    assert!(!contains(&received, &notes), "{received:?}");
    assert!(
        !contains(&received, &folder_dir),
        "never a directory: {received:?}"
    );
    assert!(folder_dir.is_dir());
}

// ---------------------------------------------------------------- failures

#[cfg(unix)]
#[tokio::test]
async fn a_failed_state_write_never_calls_the_bin_and_keeps_every_file() {
    use std::os::unix::fs::PermissionsExt;

    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let before = files(fx.root());
    let dir = fx.file(fx.auth).parent().unwrap().to_path_buf();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    if tempfile::tempfile_in(&dir).is_ok() {
        // Privileged user: permissions cannot make the write fail.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let result = fx.engine.delete_items(&[fx.login]).await;

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err(), "write into a read-only folder must fail");
    assert!(
        !bin.used.load(Ordering::SeqCst),
        "bin called: {:?}",
        bin.calls()
    );
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn an_error_after_the_bin_writes_the_trashed_files_back_before_failing() {
    let bin = FakeBin::new(Mode::Partial);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let before = files(fx.root());

    let result = fx.engine.delete_items(&[fx.auth]).await;

    assert!(
        result.is_err(),
        "a file that cannot be deleted fails the delete"
    );
    let received = bin.received();
    assert!(received.len() >= 2, "{received:?}");
    let first = received[0].strip_prefix(fx.root()).map_or_else(
        |_| {
            let canon = dunce::canonicalize(fx.root()).unwrap();
            received[0].strip_prefix(&canon).unwrap().to_path_buf()
        },
        Path::to_path_buf,
    );
    let first = first.to_string_lossy().replace('\\', "/");
    assert_eq!(
        files(fx.root()).get(&first),
        before.get(&first),
        "{first} not written back"
    );
}

// ---------------------------------------------------------------- no bin

#[tokio::test]
async fn an_engine_without_a_bin_deletes_directly() {
    let fx = Fx::new(None, NO_SERVER).await;
    let login = fx.file(fx.login);
    let before = files(fx.root());

    let receipt = fx.engine.delete_items(&[fx.login]).await.unwrap();

    assert!(!login.exists());
    assert!(
        receipt.warnings.is_empty(),
        "{:?}",
        codes(&receipt.warnings)
    );
    fx.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(files(fx.root()), before);

    let rev = fx.revision().await;
    let envs = fx.env_files();
    fx.engine.delete_environment(fx.dev, rev).await.unwrap();
    assert_eq!(
        fx.env_files().len(),
        envs.len() - 1,
        "Dev's file not deleted"
    );
}

#[test]
fn the_engine_exports_the_os_bin_the_app_attaches() {
    fn attachable<T: TrashBin + 'static>(_: fn() -> T) {}
    attachable(sendrook_engine::OsTrash::new);
}

/// A bin attached through one engine is seen by every engine over the same shared state.
#[tokio::test]
async fn the_bin_is_shared_by_every_engine_of_the_app() {
    let bin = FakeBin::new(Mode::Keep);
    let fx = Fx::new(Some(bin.clone()), NO_SERVER).await;
    let other = Engine::with_shared(fx.shared.clone());
    other.open_workspace(fx.root()).await.unwrap();
    let login = other.item_file(fx.login).unwrap();

    other.delete_items(&[fx.login]).await.unwrap();

    assert!(contains(&bin.received(), &login), "{:?}", bin.received());
}
