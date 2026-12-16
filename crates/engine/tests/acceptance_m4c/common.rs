//! Shared fixtures of the interop engine suite: the M3/M3B builders, engine over a temp
//! workspace and injected `MemoryStore` (re-exported), the `drop/` tree (shared with the
//! `sendrook-import` suite), the `cv-api` workspace, batch shortcuts and tree lookups.

#![allow(dead_code)]

#[path = "../acceptance_m3b/common.rs"]
mod m3b;
pub use m3b::*;

#[path = "../../../import/tests/acceptance_m4c/drop.rs"]
mod drop;
pub use drop::*;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sendrook_engine::SharedOptions;
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, DigestAuth, Example, ExampleBody, ExampleResponse,
    ExportFormat, Exported, Extra, HttpVersion, Id, ImportBatch, ImportItem, ImportItemKind,
    ImportReport, ImportSource, Item, MultipartPart, ParentRef, PartValue, RawLang, TreeNode,
    Workspace,
};
use sendrook_storage::{MemoryStore, SecretError, SecretStore};

// ---------------------------------------------------------------- engine + batches

/// An empty saved workspace opened with the injected `store`.
pub async fn empty_ws(store: &Arc<MemoryStore>) -> (Fx, Workspace) {
    let ws = workspace(vec![]);
    let fx = open(&ws, opts(store)).await;
    (fx, ws)
}

/// The `drop/` fixture under a fresh temp dir; returns `(guard, drop dir)`.
pub fn drop_dir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = write_drop(tmp.path());
    (tmp, dir)
}

/// `import_preview_paths(paths)`, panicking with the error.
pub async fn preview(fx: &Fx, paths: &[PathBuf]) -> ImportBatch {
    fx.engine
        .import_preview_paths(paths.to_vec())
        .await
        .unwrap_or_else(|e| panic!("preview {paths:?}: {e:?}"))
}

pub fn all_items(batch: &ImportBatch) -> Vec<&ImportItem> {
    batch.sources.iter().flat_map(|s| s.items.iter()).collect()
}

pub fn all_keys(batch: &ImportBatch) -> Vec<String> {
    all_items(batch).iter().map(|i| i.key.clone()).collect()
}

pub fn default_keys(batch: &ImportBatch) -> Vec<String> {
    all_items(batch)
        .iter()
        .filter(|i| i.included_default)
        .map(|i| i.key.clone())
        .collect()
}

/// The source named `name`.
pub fn source<'a>(batch: &'a ImportBatch, name: &str) -> &'a ImportSource {
    batch
        .sources
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| {
            let have: Vec<&str> = batch.sources.iter().map(|s| s.name.as_str()).collect();
            panic!("no source {name} in {have:?}")
        })
}

/// The item of `kind` named `name` in `source`.
pub fn item<'a>(source: &'a ImportSource, kind: ImportItemKind, name: &str) -> &'a ImportItem {
    source
        .items
        .iter()
        .find(|i| i.kind == kind && i.name == name)
        .unwrap_or_else(|| panic!("no {kind:?} {name} in {:#?}", source.items))
}

/// `import_commit` under the workspace at the current vars revision.
pub async fn commit(fx: &Fx, batch: &ImportBatch, include: Vec<String>) -> ImportReport {
    fx.engine
        .import_commit(batch.id, ParentRef::Workspace, include, fx.revision().await)
        .await
        .unwrap_or_else(|e| panic!("commit: {e:?}"))
}

/// Every warning of the batch: batch-level then each source's.
pub fn batch_warnings(batch: &ImportBatch) -> Vec<&Diagnostic> {
    batch
        .warnings
        .iter()
        .chain(batch.sources.iter().flat_map(|s| s.warnings.iter()))
        .collect()
}

/// `(file, reason)` of each `import.file_skipped` warning in `warnings`.
pub fn skipped(warnings: &[Diagnostic]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = with_code(warnings, "import.file_skipped")
        .into_iter()
        .map(|w| {
            (
                w.args.get("file").cloned().unwrap_or_default(),
                w.args.get("reason").cloned().unwrap_or_default(),
            )
        })
        .collect();
    out.sort();
    out
}

// ---------------------------------------------------------------- tree lookups

pub fn find_node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            find_node(&n.children, name)
        }
    })
}

pub async fn root_names(fx: &Fx) -> Vec<String> {
    let tree = fx.engine.tree().await.unwrap();
    tree.nodes.iter().map(|n| n.name.clone()).collect()
}

pub async fn id_of(fx: &Fx, name: &str) -> Id {
    let tree = fx.engine.tree().await.unwrap();
    find_node(&tree.nodes, name)
        .unwrap_or_else(|| panic!("no node {name} in {tree:#?}"))
        .id
}

/// Requests under `node`, depth first.
pub fn request_count(node: &TreeNode) -> usize {
    node.children
        .iter()
        .map(|c| match c.method {
            Some(_) => 1,
            None => request_count(c),
        })
        .sum()
}

/// Relative paths of every file under `dir` with suffix `suffix`.
pub fn files_with(dir: &Path, suffix: &str) -> Vec<String> {
    files(dir)
        .into_keys()
        .filter(|k| k.ends_with(suffix))
        .collect()
}

// ---------------------------------------------------------------- secret store spy

/// A secret store recording every `set` value (and serving them back).
#[derive(Default)]
pub struct SpyStore(pub Mutex<Vec<(String, String)>>);

impl SpyStore {
    pub fn values(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(_, v)| v.clone())
            .collect()
    }
}

impl SecretStore for SpyStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone()))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().push((key.into(), value.into()));
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().retain(|(k, _)| k != key);
        Ok(())
    }
}

pub fn spy_opts(spy: &Arc<SpyStore>) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            spy.clone() as Arc<dyn SecretStore>
        )),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

// ---------------------------------------------------------------- cv-api

pub const LIST_BODY: &str = r#"[{"id":1}]"#;
pub const LIST_BODY_PATH: &str = "examples/list-users.json";
/// Value of the secret `token` in the store.
pub const TOKEN_VALUE: &str = "tok-st0re-77";

fn digest(u: &str, p: &str) -> Auth {
    Auth::Digest(DigestAuth {
        username: u.into(),
        password: p.into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    })
}

fn multipart() -> Body {
    Body::Multipart {
        parts: vec![
            MultipartPart::new(
                "note",
                PartValue::Text {
                    value: "hi".into(),
                    extra: Extra::new(),
                },
            ),
            MultipartPart::new(
                "avatar",
                PartValue::File {
                    path: "files/a.png".into(),
                    content_type: None,
                    extra: Extra::new(),
                },
            ),
        ],
        extra: Extra::new(),
    }
}

/// The `cv-api` collection: `CV API` → `Users` (`List users`, `Get user`, `Create user`,
/// `List users (copy)`), `Auth` (`Login`, `Upload`, `Legacy`), `Ping`; plus the example
/// `200 OK` of `List users`.
pub fn cv_api() -> (Collection, Example) {
    let mut list = request("List users", "GET", "{{baseUrl}}/users");
    list.params = vec![kv("page", "1")];
    let mut get = request("Get user", "GET", "{{baseUrl}}/users/:id");
    get.path_params = vec![kv("id", "42")];
    let mut create = request("Create user", "POST", "{{baseUrl}}/users");
    create.body = Body::raw(RawLang::Json, r#"{"name":"Ann"}"#);
    let copy = request("List users (copy)", "GET", "{{baseUrl}}/users");
    let mut users = folder(
        "Users",
        vec![
            Item::Request(list.clone()),
            Item::Request(get),
            Item::Request(create),
            Item::Request(copy),
        ],
    );
    users.headers = vec![kv("X-Team", "core")];

    let mut login = request("Login", "POST", "{{baseUrl}}/auth/login");
    login.auth = basic("ann", "hunter2");
    let mut upload = request("Upload", "POST", "{{baseUrl}}/upload");
    upload.body = multipart();
    let mut legacy = request("Legacy", "GET", "{{baseUrl}}/legacy");
    legacy.auth = digest("ann", "pw-d1gest");
    let auth = folder(
        "Auth",
        vec![
            Item::Request(login),
            Item::Request(upload),
            Item::Request(legacy),
        ],
    );
    let ping = request("Ping", "GET", "https://status.cv.test/ping");

    let mut cv = collection(
        "CV API",
        vec![Item::Folder(users), Item::Folder(auth), Item::Request(ping)],
    );
    cv.variables = vec![var("baseUrl", "http://127.0.0.1:3000"), secret_var("token")];
    cv.headers = vec![kv("X-Api-Key", "live-abc123")];
    cv.auth = bearer("{{token}}");

    let example = Example {
        id: Id::new(),
        request_id: list.id,
        name: "200 OK".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "sid=s3cr3t".into()),
            ],
            body: ExampleBody::File {
                path: LIST_BODY_PATH.into(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    };
    (cv, example)
}

/// Opens a workspace holding `collections` and `example` (body written where saving the
/// workspace placed it), with the secret `token` of the first collection in the store.
pub async fn open_with(collections: Vec<Collection>, example: Option<Example>) -> Fx {
    let store = store();
    let mut ws = workspace(collections);
    if let Some(e) = example {
        ws.examples.insert(e.id, e);
    }
    if let Some(c) = ws.collections.first() {
        put(
            &store,
            &store_key(ws.id, &c.id.to_string(), "token"),
            TOKEN_VALUE,
        );
    }
    let fx = open(&ws, opts(&store)).await;
    let saved = sendrook_workspace::open(fx.dir.path()).expect("saved workspace");
    for e in saved.workspace.examples.values() {
        let ExampleBody::File { path } = &e.response.body;
        write_file(&fx.path(path), LIST_BODY.as_bytes());
    }
    write_file(&fx.path("files/a.png"), b"\x89PNG\r\n\x1a\n");
    fx
}

/// The `cv-api` workspace opened, `patch` applied to the collection first.
pub async fn cv_with(patch: impl FnOnce(&mut Collection)) -> Fx {
    let (mut cv, example) = cv_api();
    patch(&mut cv);
    open_with(vec![cv], Some(example)).await
}

pub async fn cv() -> Fx {
    cv_with(|_| {}).await
}

/// `export_items(<node name>, format)`, panicking with the error.
pub async fn export(fx: &Fx, name: &str, format: ExportFormat) -> Exported {
    let id = id_of(fx, name).await;
    fx.engine
        .export_items(id, format)
        .await
        .unwrap_or_else(|e| panic!("export {name} {format:?}: {e:?}"))
}

pub fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

pub fn yaml_text(text: &str) -> serde_json::Value {
    sendrook_model::from_yaml(text).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

/// The locations of every `export.credential_masked` warning.
pub fn masked_locations(warnings: &[Diagnostic]) -> Vec<String> {
    with_code(warnings, "export.credential_masked")
        .into_iter()
        .map(|w| w.args.get("location").cloned().unwrap_or_default())
        .collect()
}
