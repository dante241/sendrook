//! Shared fixtures of the M4 engine suite: the M3B/M3 builders, recording server and
//! injected `MemoryStore` (re-exported), the hand-built import fixtures of
//! `crates/import/tests/acceptance_m4/fixtures/`, tree lookups and import shortcuts.

#![allow(dead_code)]

#[path = "../acceptance_m3b/common.rs"]
mod m3b;
pub use m3b::*;

use std::path::PathBuf;
use std::sync::Arc;

use sendrook_engine::{MemoryStore, SecretError, SecretStore};
use sendrook_model::{Id, ImportReport, ParentRef, TreeNode, Workspace, WorkspaceTree};

/// A hand-built import fixture (one copy shared with the `sendrook-import` suite).
pub fn import_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../import/tests/acceptance_m4/fixtures")
        .join(name)
}

pub const SHOP: &str = "shop.postman_collection.json";
pub const DEV: &str = "dev.postman_environment.json";
pub const GLOBALS: &str = "workspace.postman_globals.json";

/// Empty saved workspace opened on an engine with the injected `store`.
pub async fn empty(store: &Arc<MemoryStore>) -> (Fx, Workspace) {
    let ws = workspace(vec![]);
    let fx = open(&ws, opts(store)).await;
    (fx, ws)
}

/// Previews fixture `name` and commits it under `parent` at the current revision.
pub async fn import(fx: &Fx, name: &str, parent: ParentRef) -> ImportReport {
    let preview = fx
        .engine
        .import_preview_file(import_fixture(name))
        .await
        .unwrap_or_else(|e| panic!("preview {name}: {e:?}"));
    fx.engine
        .import_commit(preview.id, parent, fx.revision().await)
        .await
        .unwrap_or_else(|e| panic!("commit {name}: {e:?}"))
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

pub fn node<'a>(tree: &'a WorkspaceTree, name: &str) -> &'a TreeNode {
    find_node(&tree.nodes, name).unwrap_or_else(|| panic!("no node {name} in {tree:#?}"))
}

pub fn child_names(n: &TreeNode) -> Vec<&str> {
    n.children.iter().map(|c| c.name.as_str()).collect()
}

pub async fn id_of(fx: &Fx, name: &str) -> Id {
    node(&fx.engine.tree().await.unwrap(), name).id
}

/// Relative paths of the request / folder / collection files under the workspace root.
pub fn item_files(fx: &Fx) -> Vec<String> {
    files(fx.root())
        .into_keys()
        .filter(|k| {
            k.ends_with(".req.yaml")
                || k.ends_with("_folder.yaml")
                || k.ends_with("_collection.yaml")
        })
        .collect()
}

/// A secret store that is always locked.
pub struct LockedStore;

impl SecretStore for LockedStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Locked)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }
}

/// The value of the first POSIX-quoted argument after `flag` in shell text `text`.
pub fn shell_arg(text: &str, flag: &str) -> String {
    let at = text
        .find(flag)
        .unwrap_or_else(|| panic!("no {flag} in\n{text}"));
    let rest = text[at + flag.len()..].trim_start();
    let mut rest = rest
        .strip_prefix('\'')
        .unwrap_or_else(|| panic!("{flag} argument is not single-quoted in\n{text}"));
    let mut out = String::new();
    loop {
        let end = rest.find('\'').expect("unterminated quote");
        out.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix("\\''") {
            Some(r) => {
                out.push('\'');
                rest = r;
            }
            None => return out,
        }
    }
}
