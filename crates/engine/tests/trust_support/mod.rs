//! Fixtures for the workspace trust and item scripts tests: engines over a temporary
//! settings file and an in-memory secret store, saved workspaces with scripts.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, Body, Collection, Extra, Folder, Id, Item, Request, RequestSettings, Scripts,
    TrustedWorkspace, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_workspace::FileIndex;

/// An engine whose user settings live in `settings` (a file path).
pub fn engine(settings: &Path) -> Engine {
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            settings_path: Some(settings.to_path_buf()),
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

pub fn scripts(pre: &str, post: &str) -> Scripts {
    Scripts {
        pre_request: pre.into(),
        post_response: post.into(),
        ..Scripts::default()
    }
}

pub fn request(name: &str, scripts: Scripts) -> Request {
    Request {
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
        scripts,
        assertions: vec![],
    }
}

pub fn folder(name: &str, scripts: Scripts, items: Vec<Item>) -> Folder {
    Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items,
        extra: Extra::new(),
        scripts,
    }
}

pub fn collection(name: &str, scripts: Scripts, items: Vec<Item>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items,
        extra: Extra::new(),
        scripts,
    }
}

pub fn workspace(name: &str, collections: Vec<Collection>) -> Workspace {
    Workspace {
        default_env: None,
        id: Id::new(),
        name: name.into(),
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections,
        examples: Default::default(),
        variables: vec![],
        environments: vec![],
        extra: Extra::new(),
    }
}

/// Collection `Team API` (pre-request) → folder `Users` (post-response) → request
/// `Echo user` (both blocks); folder `Plain` → request `Ping` and root request `Me`
/// without scripts. Census: 4 blocks, collection, 1 folder, 1 request.
pub fn scripted(name: &str) -> Workspace {
    let echo = request("Echo user", scripts("e1();", "e2();"));
    let users = folder("Users", scripts("", "f();"), vec![Item::Request(echo)]);
    let plain = folder(
        "Plain",
        Scripts::default(),
        vec![Item::Request(request("Ping", Scripts::default()))],
    );
    let me = request("Me", Scripts::default());
    let c = collection(
        "Team API",
        scripts("c();", ""),
        vec![Item::Folder(users), Item::Folder(plain), Item::Request(me)],
    );
    workspace(name, vec![c])
}

/// Saves `ws` into `dir` (created) and returns `dir`.
pub fn save(dir: &Path, ws: &Workspace) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
    dir.to_path_buf()
}

/// Id of the workspace saved at `dir`, read from its files.
pub fn ws_id(dir: &Path) -> Id {
    sendrook_workspace::open(dir).unwrap().workspace.id
}

pub fn canonical(dir: &Path) -> String {
    dunce::canonicalize(dir)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

pub fn trusted(engine: &Engine) -> Vec<TrustedWorkspace> {
    engine.user_settings().trusted_workspaces
}

/// The trusted entries as stored in the settings file.
pub fn trusted_on_disk(settings: &Path) -> Vec<TrustedWorkspace> {
    Engine::load_user_settings(settings)
        .unwrap()
        .trusted_workspaces
}

/// Copies the directory tree `from` into `to`.
pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub async fn state(e: &Engine) -> sendrook_model::TrustState {
    e.workspace_trust().await.unwrap().state
}

/// Commits every item of `batch` at the workspace root.
pub async fn commit(e: &Engine, batch: sendrook_model::ImportBatch) {
    let keys = batch
        .sources
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.key.clone()));
    let rev = e.environments().await.unwrap().revision;
    e.import_commit(
        batch.id,
        sendrook_model::ParentRef::Workspace,
        keys.collect(),
        rev,
    )
    .await
    .unwrap();
}

/// A Postman v2.1 collection with one request and no event, as text.
pub fn no_script_postman() -> String {
    serde_json::json!({
        "info": {
            "name": "Quiet",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{"name": "Q", "request": {"method": "GET", "url": "https://x.test/"}}]
    })
    .to_string()
}

pub fn old_postman() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../import/tests/fixtures/postman/old.postman_collection.json")
}
