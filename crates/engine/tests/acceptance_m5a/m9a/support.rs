//! Spec workspaces: a temp workspace created on an engine (so trusted) over an
//! in-memory secret store and a recording trash bin, the texts of
//! `sendrook_spec::fixture` copied into `specs/` with `std::fs`, the generated `Pets API`
//! collection, and scenario S (that collection edited by the user, then `PETS_V2` written
//! over `specs/pets.yaml` outside the app).

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions, TrashBin};
use sendrook_model::{
    Collection, Folder, Id, Item, KeyValue, Request, RequestEdit, Scripts, SyncPlan, SyncReport,
    TreeNode, Variable, Workspace, WorkspaceTemplate, WorkspaceTree,
};
pub use sendrook_spec::fixture::{PETS_SWAGGER2, PETS_V1, PETS_V2, PETS_V3, USERS_SPEC, big_spec};
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, timeout};

pub const PETS: &str = "specs/pets.yaml";
pub const USERS: &str = "specs/users.openapi.yaml";
/// Upper bound of every awaited result.
pub const WAIT: Duration = Duration::from_secs(5);
/// External spec changes are reported within this long.
pub const BUDGET: Duration = Duration::from_secs(2);
/// How long to listen when expecting no event (longer than the budget).
pub const QUIET: Duration = Duration::from_millis(2500);
/// The post-response script scenario S adds to `Create pet`.
pub const POST_SCRIPT: &str = r#"pm.test("ok", () => {})"#;

// ---------------------------------------------------------------- trash

/// A trash bin moving every path into its own temp folder, recording the paths.
pub struct Bin {
    pub got: Mutex<Vec<PathBuf>>,
    store: TempDir,
}

impl TrashBin for Bin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            let n = self.got.lock().unwrap().len();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(p, self.store.path().join(format!("{n}-{name}")))?;
            self.got.lock().unwrap().push(p.clone());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- workspace

pub struct Fx {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub bin: Arc<Bin>,
    pub engine: Engine,
}

fn engine(data: &Path, bin: &Arc<Bin>) -> Engine {
    let store = Arc::new(MemoryStore::default());
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store as Arc<dyn SecretStore>,
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
        .with_trash(bin.clone() as Arc<dyn TrashBin>)
}

/// A new workspace `spec-api` with `specs` (path under the root, text) written to disk.
pub async fn fx(specs: &[(&str, &str)]) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(tmp.path()).unwrap().join("spec-api");
    let data = tempfile::tempdir().unwrap();
    let bin = Arc::new(Bin {
        got: Mutex::new(vec![]),
        store: tempfile::tempdir().unwrap(),
    });
    let engine = engine(data.path(), &bin);
    engine
        .create_workspace(&root, "spec-api", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let fx = Fx {
        tmp,
        root,
        data,
        bin,
        engine,
    };
    for (path, text) in specs {
        fx.put(path, text.as_bytes());
    }
    fx
}

impl Fx {
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes `bytes` to `rel`, as another program would.
    pub fn put(&self, rel: &str, bytes: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    pub fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap()
    }

    /// Same workspace on a new engine (same data dir and bin); `edit` runs on disk between.
    pub async fn reopen(self, edit: impl FnOnce(&mut Workspace)) -> Fx {
        let Fx {
            tmp,
            root,
            data,
            bin,
            engine: old,
        } = self;
        drop(old);
        let mut opened = sendrook_workspace::open(&root).unwrap();
        edit(&mut opened.workspace);
        sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
        let engine = engine(data.path(), &bin);
        engine.open_workspace(&root).await.unwrap();
        Fx {
            tmp,
            root,
            data,
            bin,
            engine,
        }
    }

    pub async fn vars(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    pub async fn tree(&self) -> WorkspaceTree {
        self.engine.tree().await.unwrap()
    }

    /// The id of the first node named `name` (depth first).
    pub async fn id(&self, name: &str) -> Id {
        node(&self.tree().await.nodes, name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .id
    }

    /// The workspace as saved on disk.
    pub fn model(&self) -> Workspace {
        sendrook_workspace::open(&self.root).unwrap().workspace
    }

    pub fn request(&self, id: Id) -> Request {
        find_request(&self.model(), id).unwrap_or_else(|| panic!("no request {id}"))
    }

    pub fn collection(&self, id: Id) -> Collection {
        self.model()
            .collections
            .into_iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("no collection {id}"))
    }

    pub fn folder(&self, id: Id) -> Folder {
        fn find(items: &[Item], id: Id) -> Option<Folder> {
            items.iter().find_map(|i| match i {
                Item::Folder(f) if f.id == id => Some(f.clone()),
                Item::Folder(f) => find(&f.items, id),
                Item::Request(_) => None,
            })
        }
        self.model()
            .collections
            .iter()
            .find_map(|c| find(&c.items, id))
            .unwrap_or_else(|| panic!("no folder {id}"))
    }

    /// Every file under `collections/` with its bytes.
    pub fn collection_files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            let Ok(entries) = fs::read_dir(dir) else {
                return;
            };
            for e in entries {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.insert(p.clone(), fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.path("collections"), &mut out);
        out
    }

    pub async fn commit(
        &self,
        plan: &SyncPlan,
        include: Vec<String>,
        theirs: Vec<String>,
    ) -> Result<SyncReport, EngineError> {
        let vars = self.vars().await;
        self.engine
            .spec_sync_commit(plan.id, include, theirs, vars)
            .await
    }

    /// Preview of `specs/pets.yaml` into `collection` committed with the default keys.
    pub async fn sync(&self, collection: Option<Id>) -> (SyncPlan, SyncReport) {
        let plan = self
            .engine
            .spec_sync_preview(PETS, collection)
            .await
            .unwrap();
        let report = self
            .commit(&plan, default_include(&plan), vec![])
            .await
            .unwrap();
        (plan, report)
    }

    /// Generates `Pets API` from `specs/pets.yaml`.
    pub async fn generate(&self) -> SyncReport {
        self.sync(None).await.1
    }

    /// `specs/pets.yaml` entry of `spec_list`.
    pub async fn entry(&self, path: &str) -> sendrook_model::SpecEntry {
        self.engine
            .spec_list()
            .await
            .unwrap()
            .into_iter()
            .find(|e| e.path == path)
            .unwrap_or_else(|| panic!("no entry {path}"))
    }
}

// ---------------------------------------------------------------- scenario S

pub struct S {
    pub fx: Fx,
    pub collection: Id,
    pub folder: Id,
    pub list: Id,
    pub create: Id,
    pub get: Id,
}

pub async fn scenario_s() -> S {
    Box::pin(build_s()).await
}

async fn build_s() -> S {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.generate().await;
    let e = &fx.engine;
    let (collection, folder) = (fx.id("Pets API").await, fx.id("pets").await);
    let (list, create, get) = (
        fx.id("List pets").await,
        fx.id("Create pet").await,
        fx.id("Get pet").await,
    );
    e.rename_item(list, "All pets").await.unwrap();
    e.edit_request(get, RequestEdit::Headers(vec![kv("X-Trace", "1")]))
        .await
        .unwrap();
    e.save_request(get).await.unwrap();
    let scripts = Scripts {
        post_response: POST_SCRIPT.into(),
        ..Scripts::default()
    };
    e.edit_request(create, RequestEdit::Scripts(scripts))
        .await
        .unwrap();
    e.save_request(create).await.unwrap();
    e.rename_item(folder, "Pet ops").await.unwrap();
    let config = e.item_config(collection).await.unwrap();
    let mut variables = config.variables;
    variables.push(var("token", "abc"));
    e.set_item_config(
        collection,
        variables,
        config.headers,
        config.auth,
        config.revision,
    )
    .await
    .unwrap();
    fx.put(PETS, PETS_V2.as_bytes());
    S {
        fx,
        collection,
        folder,
        list,
        create,
        get,
    }
}

impl S {
    pub async fn preview(&self) -> SyncPlan {
        self.fx
            .engine
            .spec_sync_preview(PETS, Some(self.collection))
            .await
            .unwrap()
    }

    /// The default commit of a fresh preview.
    pub async fn commit_default(&self) -> (SyncPlan, SyncReport) {
        self.fx.sync(Some(self.collection)).await
    }
}

/// Scenario S′: scenario S after its default commit, then `PETS_V3` written over the spec.
pub async fn scenario_s_prime() -> S {
    let s = scenario_s().await;
    s.commit_default().await;
    s.fx.put(PETS, PETS_V3.as_bytes());
    s
}

// ---------------------------------------------------------------- helpers

/// The default selection of the UI: every `add:`/`upd:`/`mov:` key.
pub fn default_include(plan: &SyncPlan) -> Vec<String> {
    let added = plan.added.iter().map(|a| a.key.clone());
    let updated = plan.updated.iter().map(|u| u.key.clone());
    let moved = plan.moved.iter().map(|m| m.key.clone());
    added.chain(updated).chain(moved).collect()
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

pub fn var(key: &str, value: &str) -> Variable {
    serde_json::from_value(serde_json::json!({"key": key, "value": value})).unwrap()
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Code and args of an engine error.
pub fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

pub fn node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            node(&n.children, name)
        }
    })
}

pub fn find_request(ws: &Workspace, id: Id) -> Option<Request> {
    fn find(items: &[Item], id: Id) -> Option<Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r.clone()),
            Item::Request(_) => None,
            Item::Folder(f) => find(&f.items, id),
        })
    }
    ws.collections.iter().find_map(|c| find(&c.items, id))
}

/// Ids of the requests of `items` in tree order.
pub fn request_ids(items: &[Item]) -> Vec<Id> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![r.id],
            Item::Folder(f) => request_ids(&f.items),
        })
        .collect()
}

/// `extra.openapi` of an item, `Value::Null` when absent.
pub fn openapi(extra: &sendrook_model::Extra) -> Value {
    extra.get("openapi").cloned().unwrap_or(Value::Null)
}

pub fn is_hex16(s: &str) -> bool {
    s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The first value received within `budget`.
pub async fn next<T: Clone>(rx: &mut Receiver<T>, budget: Duration) -> T {
    timeout(budget, rx.recv())
        .await
        .unwrap_or_else(|_| panic!("nothing received within {budget:?}"))
        .unwrap()
}

/// Every value received during `window`.
pub async fn collect<T: Clone>(rx: &mut Receiver<T>, window: Duration) -> Vec<T> {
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
