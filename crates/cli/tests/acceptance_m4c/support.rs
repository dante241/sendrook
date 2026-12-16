//! Helpers of the interop CLI suite: the `sendrook` binary, an in-process engine over the
//! same workspace, Fluent lookups and file snapshots.

#![allow(dead_code)]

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

pub fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-acceptance_m4c"),
    );
    cmd.env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG")
        .env_remove("LANGUAGE")
        .env("SENDROOK_SECRET_STORE", "none")
        .timeout(Duration::from_secs(60));
    cmd
}

pub fn run(args: &[&str]) -> Output {
    sendrook().args(args).output().unwrap()
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn code(out: &Output) -> Option<i32> {
    out.status.code()
}

pub fn assert_ok(out: &Output) {
    assert_eq!(code(out), Some(0), "stderr: {}", stderr(out));
}

pub fn s(path: &Path) -> &str {
    path.to_str().unwrap()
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
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(store)),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

/// An empty workspace on disk.
pub fn empty_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    block_on(engine().create_workspace(dir.path(), "Interop Cli", WorkspaceTemplate::Empty))
        .unwrap();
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

/// Names of the root nodes of the workspace at `dir` (opened in process).
pub fn roots(dir: &Path) -> Vec<String> {
    let engine = engine();
    block_on(engine.open_workspace(dir)).unwrap();
    let tree = block_on(engine.tree()).unwrap();
    tree.nodes.iter().map(|n| n.name.clone()).collect()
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

/// An engine opened on `dir` and the id of node `name`.
pub fn opened(dir: &Path, name: &str) -> (Engine, Id) {
    let engine = engine();
    block_on(engine.open_workspace(dir)).unwrap();
    let tree = block_on(engine.tree()).unwrap();
    let id = find_node(&tree.nodes, name)
        .unwrap_or_else(|| panic!("no {name} in {tree:#?}"))
        .id;
    (engine, id)
}

/// The path `sendrook export` takes for container `id`: its directory.
pub fn container_path(engine: &Engine, id: Id) -> PathBuf {
    let file = engine.item_file(id).unwrap();
    if file.is_dir() {
        file
    } else {
        file.parent().unwrap().to_path_buf()
    }
}
