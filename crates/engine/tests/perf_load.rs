//! Opening a workspace of 5,000 requests stays within the load budget
//! (500 ms, or `SENDROOK_PERF_BUDGET_MS` on slower machines). Run with `--release`;
//! a debug build skips the check unless `SENDROOK_PERF_BUDGET_MS` is set.

use std::path::Path;
use std::time::{Duration, Instant};

use sendrook_engine::Engine;
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Folder, Id, Item, NodeKind, Request,
    RequestSettings, TreeNode, Workspace,
};
use sendrook_workspace::FileIndex;

const FOLDERS: usize = 50;
const PER_FOLDER: usize = 100;
const DEFAULT_BUDGET_MS: u64 = 500;

/// The load budget, or `None` (check skipped) in a debug build without
/// `SENDROOK_PERF_BUDGET_MS`.
fn budget() -> Option<Duration> {
    match std::env::var("SENDROOK_PERF_BUDGET_MS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(ms) => Some(Duration::from_millis(ms)),
        None if cfg!(debug_assertions) => {
            eprintln!(
                "perf budget skipped: debug build (use --release or set SENDROOK_PERF_BUDGET_MS)"
            );
            None
        }
        None => Some(Duration::from_millis(DEFAULT_BUDGET_MS)),
    }
}

fn request(n: usize) -> Request {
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
        name: format!("request {n}"),
        method: "GET".into(),
        url: format!("http://127.0.0.1:9/r/{n}"),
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
    }
}

/// One collection of `FOLDERS` folders × `PER_FOLDER` requests, saved at `dir`.
fn save_large_workspace(dir: &Path) {
    let items = (0..FOLDERS)
        .map(|f| {
            Item::Folder(Folder {
                variables: vec![],
                headers: vec![],
                id: Id::new(),
                name: format!("folder {f}"),
                auth: Auth::Inherit,
                settings: RequestSettings::default(),
                items: (0..PER_FOLDER)
                    .map(|r| Item::Request(request(f * PER_FOLDER + r)))
                    .collect(),
                description: String::new(),
                extra: Extra::new(),
                scripts: Default::default(),
            })
        })
        .collect();
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "large".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections: vec![Collection {
            variables: vec![],
            headers: vec![],
            id: Id::new(),
            name: "api".into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            items,
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    sendrook_workspace::save(&ws, dir, &mut FileIndex::default()).unwrap();
}

fn count_requests(nodes: &[TreeNode]) -> usize {
    nodes
        .iter()
        .map(|n| usize::from(n.kind == NodeKind::Request) + count_requests(&n.children))
        .sum()
}

#[test]
fn opening_5000_requests_is_within_the_load_budget() {
    let _serial = crate::serial_guard();
    let Some(budget) = budget() else { return };
    let dir = tempfile::tempdir().unwrap();
    save_large_workspace(dir.path());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    let start = Instant::now();
    let snapshot = rt.block_on(engine.open_workspace(dir.path())).unwrap();
    let elapsed = start.elapsed();

    assert_eq!(count_requests(&snapshot.tree.nodes), FOLDERS * PER_FOLDER);
    assert!(
        elapsed < budget,
        "opening {} requests took {elapsed:?}, budget {budget:?}",
        FOLDERS * PER_FOLDER
    );
}
