//! Fixtures of the batch import tests: the M3/M3B engine builders (re-exported), the
//! shared `drop/` tree (Bruno `auth/`, `checkout.har`, `swagger.json`, `notes.txt`,
//! hidden `.git/`), batch shortcuts, tree lookups and a recording secret store.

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
    Diagnostic, Id, ImportBatch, ImportItem, ImportItemKind, ImportReport, ImportSource, ParentRef,
    TreeNode, Workspace,
};
use sendrook_storage::{MemoryStore, SecretError, SecretStore};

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

/// An empty workspace and the batch of `[drop/]`.
pub async fn drop_batch() -> (tempfile::TempDir, Fx, ImportBatch) {
    let (tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    (tmp, fx, batch)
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
        .unwrap_or_else(|| panic!("no source {name} in {:#?}", batch.sources))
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

/// Sorted `(file, reason)` of each `import.file_skipped` warning in `warnings`.
pub fn skipped(warnings: &[Diagnostic]) -> Vec<(String, String)> {
    let arg = |w: &Diagnostic, k: &str| w.args.get(k).cloned().unwrap_or_default();
    let mut out: Vec<(String, String)> = with_code(warnings, "import.file_skipped")
        .into_iter()
        .map(|w| (arg(w, "file"), arg(w, "reason")))
        .collect();
    out.sort();
    out
}

/// `pairs` as owned `(file, reason)` tuples.
pub fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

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

/// Relative paths of every file under `dir` ending with `suffix`.
pub fn files_with(dir: &Path, suffix: &str) -> Vec<String> {
    files(dir)
        .into_keys()
        .filter(|k| k.ends_with(suffix))
        .collect()
}

/// The M4 Postman environment fixture (`token` secret with a value).
pub fn postman_env() -> Vec<u8> {
    std::fs::read(
        repo_root().join("crates/import/tests/acceptance_m4/fixtures/dev.postman_environment.json"),
    )
    .unwrap()
}

/// A secret store recording every `set` value (and serving them back).
#[derive(Default)]
pub struct SpyStore(pub Mutex<Vec<(String, String)>>);

impl SpyStore {
    pub fn values(&self) -> Vec<String> {
        let all = self.0.lock().unwrap();
        all.iter().map(|(_, v)| v.clone()).collect()
    }
}

impl SecretStore for SpyStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        let all = self.0.lock().unwrap();
        Ok(all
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
