//! Helpers of the multi-source import / HAR + OpenAPI export CLI suite: the `sendrook`
//! binary, the shared `drop/` tree, a tiny `CV API` Postman file, an in-process engine
//! over the same workspace and Fluent lookups.

#![allow(dead_code)]

#[path = "../../../import/tests/acceptance_m4c/drop.rs"]
mod drop;

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, TreeNode, WorkspaceTemplate};
use sendrook_storage::{MemoryStore, SecretStore};

/// Postman v2.1 collection `CV API`: folder `Users` → `List users`, `Get user`.
pub const CV_API_POSTMAN: &str = r#"{
  "info": {"name": "CV API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
  "variable": [{"key": "baseUrl", "value": "http://127.0.0.1:3000"}],
  "item": [{"name": "Users", "item": [
    {"name": "List users", "request": {"method": "GET", "url": "{{baseUrl}}/users?page=1",
      "header": [{"key": "X-Team", "value": "core"}]}},
    {"name": "Get user", "request": {"method": "GET", "url": "{{baseUrl}}/users/:id"}}
  ]}]
}"#;

pub fn run(args: &[&str]) -> Output {
    Command::cargo_bin("sendrook")
        .unwrap()
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE")
        .env("SENDROOK_SECRET_STORE", "none")
        // Never the machine's user settings (trust, recent workspaces).
        .env(
            "SENDROOK_DATA_DIR",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-interop_cli_m4c"),
        )
        .timeout(Duration::from_secs(60))
        .args(args)
        .output()
        .unwrap()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn assert_exit(out: &Output, code: i32) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "stdout: {}\nstderr: {}",
        stdout(out),
        stderr(out)
    );
}

pub fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// `sendrook import <paths>... --workspace <ws> <extra>...`.
pub fn import(paths: &[PathBuf], ws: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["import"];
    args.extend(paths.iter().map(|p| s(p)));
    args.extend(["--workspace", s(ws)]);
    args.extend_from_slice(extra);
    run(&args)
}

/// The `drop/` tree written into a temp dir: (temp dir, `drop/`).
pub fn dropped() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = drop::write_drop(tmp.path());
    (tmp, dir)
}

pub fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

pub fn engine() -> Engine {
    let store = Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>;
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
}

/// An empty workspace on disk.
pub fn empty_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    block_on(engine().create_workspace(dir.path(), "Cli M4C", WorkspaceTemplate::Empty)).unwrap();
    dir
}

/// Every file under `dir` with its bytes.
pub fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

/// Names of the collections of the workspace at `dir`.
pub fn roots(dir: &Path) -> Vec<String> {
    let engine = engine();
    block_on(engine.open_workspace(dir)).unwrap();
    let tree = block_on(engine.tree()).unwrap();
    tree.nodes.iter().map(|n| n.name.clone()).collect()
}

fn find_node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        (n.name == name)
            .then_some(n)
            .or_else(|| find_node(&n.children, name))
    })
}

/// An engine opened on `dir`, the id of node `name` and the directory `export` takes.
pub fn opened(dir: &Path, name: &str) -> (Engine, Id, PathBuf) {
    let engine = engine();
    block_on(engine.open_workspace(dir)).unwrap();
    let tree = block_on(engine.tree()).unwrap();
    let id = find_node(&tree.nodes, name)
        .unwrap_or_else(|| panic!("no {name} in {tree:#?}"))
        .id;
    let file = engine.item_file(id).unwrap();
    let path = if file.is_dir() {
        file
    } else {
        file.parent().unwrap().to_path_buf()
    };
    (engine, id, path)
}

/// The value of Fluent message `key` in `locales/<lang>/<file>`.
pub fn fluent(lang: &str, file: &str, key: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join(file);
    let text = fs::read_to_string(&path).unwrap();
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='))
        .map(|v| v.trim().to_owned())
        .unwrap_or_else(|| panic!("no {key} in {}", path.display()))
}
