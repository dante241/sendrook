//! Opening/creating a workspace is async: the file work runs off the caller's
//! runtime, so a current-thread runtime keeps scheduling other tasks while a
//! large workspace loads. The blocking wrapper refuses to run inside a runtime.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Auth, Body, Collection, Extra, Folder, Id, Item, NodeKind, Request, RequestSettings, TreeNode,
    Workspace, WorkspaceSnapshot, WorkspaceTemplate,
};
use sendrook_workspace::FileIndex;

const FOLDERS: usize = 50;
const PER_FOLDER: usize = 100;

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
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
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
        .map(|n| usize::from(matches!(n.kind, NodeKind::Request)) + count_requests(&n.children))
        .sum()
}

fn current_thread() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn ac_21_a_open_large_workspace_does_not_block_current_thread_runtime() {
    let dir = tempfile::tempdir().unwrap();
    save_large_workspace(dir.path());
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let rt = current_thread();
    let (snapshot, ticks, elapsed) = rt.block_on(async {
        let ticks = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&ticks);
        let ticker = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(10));
            loop {
                interval.tick().await;
                counter.fetch_add(1, Ordering::SeqCst);
            }
        });
        // Let the ticker take its immediate first tick before timing starts.
        tokio::task::yield_now().await;
        let start_ticks = ticks.load(Ordering::SeqCst);
        let start = Instant::now();
        let snapshot: Result<WorkspaceSnapshot, EngineError> =
            engine.open_workspace(dir.path()).await;
        let elapsed = start.elapsed();
        let ticked = ticks.load(Ordering::SeqCst) - start_ticks;
        ticker.abort();
        (snapshot.unwrap(), ticked, elapsed)
    });

    assert_eq!(
        count_requests(&snapshot.tree.nodes),
        FOLDERS * PER_FOLDER,
        "every request of the workspace is in the opened tree"
    );
    // A blocked runtime ticks ~0 times; allow 20% scheduling jitter under a loaded test run.
    let expected = (elapsed.as_millis() / 10) * 4 / 5;
    assert!(
        ticks as u128 >= expected,
        "interval ticked {ticks} times during a {elapsed:?} open, expected >= {expected}"
    );
}

#[test]
fn ac_21_d_create_workspace_blocking_inside_runtime_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let rt = current_thread();
    let err = rt
        .block_on(async { engine.create_workspace_blocking(dir.path(), "inside") })
        .expect_err("blocking call inside a runtime must fail");
    assert_eq!(err.code(), "engine.blocking_in_async");
}

#[test]
fn create_workspace_blocking_outside_runtime_creates_reopenable_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let created: WorkspaceSnapshot = engine.create_workspace_blocking(dir.path(), "cli").unwrap();
    assert_eq!(created.tree.name, "cli");

    let reopened = current_thread()
        .block_on(engine.open_workspace(dir.path()))
        .unwrap();
    assert_eq!(reopened.tree.name, "cli");
}

#[test]
fn create_workspace_is_async_and_takes_a_template() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    let created = current_thread()
        .block_on(engine.create_workspace(dir.path(), "async", WorkspaceTemplate::Empty))
        .unwrap();
    assert_eq!(created.tree.name, "async");
}

#[test]
fn workspace_relative_path_is_async_and_returns_a_string() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();

    current_thread().block_on(async {
        engine
            .create_workspace(dir.path(), "paths", WorkspaceTemplate::Empty)
            .await
            .unwrap();
        // Contract shape only; the path mapping itself is specified elsewhere.
        let _: Result<String, EngineError> = engine
            .workspace_relative_path(&dir.path().join("a.yaml"))
            .await;
    });
}
