//! Helpers of the hardened Bruno walk tests (unix): the `drop/auth` collection on its
//! own, permission locks, and a preview that fails instead of hanging.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::import_batch_support::*;
use sendrook_model::{ImportBatch, ImportSource, ParentRef, TreeNode};

pub const HANG: Duration = Duration::from_secs(20);

/// A request `.bru` named `name` (no `seq`).
pub fn request_bru(name: &str) -> String {
    format!(
        "meta {{\n  name: {name}\n  type: http\n}}\n\nget {{\n  url: http://x.test/{name}\n}}\n"
    )
}

/// The `drop/auth` Bruno collection under a fresh temp dir.
pub fn auth_dir() -> (tempfile::TempDir, PathBuf) {
    let (tmp, drop) = drop_dir();
    (tmp, drop.join("auth"))
}

pub fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Makes the file `path` unreadable.
pub fn lock_file(path: &Path) {
    set_mode(path, 0o000);
    assert!(fs::read(path).is_err(), "{} still readable", path.display());
}

/// Makes the folder `path` unlistable.
pub fn lock_dir(path: &Path) {
    set_mode(path, 0o000);
    assert!(
        fs::read_dir(path).is_err(),
        "{} still listable",
        path.display()
    );
}

/// `preview([path])` that fails instead of hanging.
pub async fn bounded(fx: &Fx, path: &Path) -> ImportBatch {
    let paths = [path.to_path_buf()];
    let walk = tokio::time::timeout(HANG, preview(fx, &paths));
    walk.await.expect("preview did not finish")
}

/// The batch of `[auth]` (previewed with a hang guard).
pub async fn auth_preview(auth: &Path) -> ImportBatch {
    let (fx, _ws) = empty_ws(&store()).await;
    bounded(&fx, auth).await
}

/// The `auth` source of `batch`, which must not have failed.
pub fn auth_of(batch: &ImportBatch) -> &ImportSource {
    let s = source(batch, "auth");
    assert!(s.error.is_none(), "{:?}", s.error);
    s
}

/// The `auth` source of `[auth]`, which must not have failed.
pub async fn auth_source(auth: &Path) -> ImportSource {
    auth_of(&auth_preview(auth).await).clone()
}

/// Previews `[path]` in a fresh workspace (hang guard), commits every item and returns
/// the resulting tree.
pub async fn import_all(path: &Path) -> Vec<TreeNode> {
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = bounded(&fx, path).await;
    let keys = all_keys(&batch);
    if !keys.is_empty() {
        let rev = fx.revision().await;
        let commit = fx
            .engine
            .import_commit(batch.id, ParentRef::Workspace, keys, rev);
        commit.await.unwrap_or_else(|e| panic!("commit: {e:?}"));
    }
    fx.engine.tree().await.unwrap().nodes
}

/// Whether a node named `name` exists in `nodes`.
pub fn imported(nodes: &[TreeNode], name: &str) -> bool {
    find_node(nodes, name).is_some()
}

/// Requests in `nodes`, depth first.
pub fn total_requests(nodes: &[TreeNode]) -> usize {
    nodes
        .iter()
        .map(|n| {
            if n.method.is_some() {
                1
            } else {
                request_count(n)
            }
        })
        .sum()
}
