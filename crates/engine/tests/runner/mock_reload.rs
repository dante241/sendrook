//! Reload of a running mock when its spec or linked collection changes, and release of
//! its port when the engine goes away or on `mock_stop_all`.
//!
//! Clause map:
//! - AC-16.a: outside write of `MOCK_USERS_V2` → `GET /v1/pets` 200, `Changed {operations: 6}`
//! - AC-16.b: `Engine::spec_save` reloads too, with no `spec://changed` for that write
//! - AC-16.c: broken spec keeps the old table, `spec.syntax`; fixed again → `error: None`
//! - AC-16.d: deleted spec keeps the old table, `spec.not_found`
//! - AC-16.e: `example_delete` / `example_save` of the engine update `examples`
//! - AC-16.f: a burst of renames serves the last content
//! - AC-17.a: dropping the engine refuses the port
//! - AC-17.b: `mock_stop_all` stops every mock

use std::path::PathBuf;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineShared, MemoryStore, SecretStore, SharedOptions,
};
use sendrook_model::{
    Id, KeyValue, MockDef, MockEvent, MockInfo, MockKnobs, MockSource, ParentRef, RequestEdit,
    RequestKind, ResponseRef, TreeNode, Variable, WorkspaceTemplate,
};
use sendrook_spec::fixture::{MOCK_USERS, MOCK_USERS_BROKEN, MOCK_USERS_V2};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio::time::{Instant, sleep, timeout};

const USERS: &str = "specs/users.yaml";
/// "reload ≤ 2 s"; "kết nối tới cổng bị từ chối ≤ 2 s".
const BUDGET: Duration = Duration::from_secs(2);
/// Upper bound of one raw HTTP exchange.
const EXCHANGE: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- fixture

struct Fx {
    _tmp: TempDir,
    _data: TempDir,
    staging: PathBuf,
    root: PathBuf,
    engine: Engine,
}

/// A trusted workspace (watched) with `specs/users.yaml` = `MOCK_USERS`.
async fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("mock-api");
    let staging = base.join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    let options = SharedOptions {
        secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::default()
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine
        .create_workspace(&root, "mock-api", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    std::fs::create_dir_all(root.join("specs")).unwrap();
    std::fs::write(root.join(USERS), MOCK_USERS).unwrap();
    Fx {
        _tmp: tmp,
        _data: data,
        staging,
        root,
        engine,
    }
}

fn def() -> MockDef {
    MockDef {
        id: Id::new(),
        name: "Users mock".into(),
        source: MockSource::Spec { path: USERS.into() },
        port: 0,
        knobs: MockKnobs::default(),
        seed: None,
        collection: None,
    }
}

impl Fx {
    /// Writes `text` to `specs/users.yaml`, as another program would.
    fn put(&self, text: &str) {
        std::fs::write(self.root.join(USERS), text).unwrap();
    }

    async fn start(&self) -> MockInfo {
        Box::pin(self.engine.mock_start(def()))
            .await
            .unwrap_or_else(|e| panic!("mock_start: {} {:?}", e.code(), e.args()))
    }

    async fn id(&self, name: &str) -> Id {
        let tree = self.engine.tree().await.unwrap();
        node(&tree.nodes, name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .id
    }

    /// Sends `request` once and saves the response as example `name`; its id.
    async fn save_example(&self, request: Id, name: &str) -> Id {
        let tab = Id::new().to_string();
        let view = Box::pin(self.engine.send_for_tab(
            &tab,
            request,
            Default::default(),
            CancellationToken::new(),
        ))
        .await
        .unwrap_or_else(|e| panic!("send: {}", e.code()))
        .expect("unexpected cancel");
        let snapshot = ResponseRef::Snapshot {
            id: view.snapshot_id,
        };
        let saved = self
            .engine
            .example_save(request, snapshot, name.into(), false);
        saved.await.unwrap().summary.id
    }
}

/// A `MOCK_USERS` mock with the watcher settled.
async fn running() -> (Fx, MockInfo) {
    let fx = fx().await;
    sleep(Duration::from_millis(500)).await;
    let info = fx.start().await;
    (fx, info)
}

fn node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            node(&n.children, name)
        }
    })
}

fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

/// The first `Changed` of mock `id` within `BUDGET` that `ok` accepts.
async fn changed_where(
    rx: &mut broadcast::Receiver<MockEvent>,
    id: Id,
    ok: impl Fn(&MockInfo) -> bool,
) -> MockInfo {
    let end = Instant::now() + BUDGET;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(MockEvent::Changed { info })) if info.id == id && ok(&info) => return info,
            Ok(Ok(_)) => {}
            Ok(Err(broadcast::error::RecvError::Lagged(_))) => {}
            Ok(Err(e)) => panic!("mock events closed: {e}"),
            Err(_) => panic!("no matching Changed within 2 s"),
        }
    }
}

/// `probe` until it returns `Some`, within `budget`.
async fn eventually<T, F, Fut>(budget: Duration, mut probe: F) -> Option<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let end = Instant::now() + budget;
    loop {
        if let Some(v) = probe().await {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        sleep(Duration::from_millis(50)).await;
    }
}

/// `GET /v1/pets` once it answers 200 within `BUDGET`.
async fn pets_served(port: u16) -> Option<Reply> {
    eventually(BUDGET, || async move {
        let r = get(port, "/v1/pets", &[]).await;
        (r.status == 200).then_some(r)
    })
    .await
}

/// Whether a connection to `127.0.0.1:port` is refused within `BUDGET`.
async fn refused(port: u16) -> bool {
    eventually(BUDGET, || async move {
        match TcpStream::connect(("127.0.0.1", port)).await {
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => Some(()),
            _ => None,
        }
    })
    .await
    .is_some()
}

// ---------------------------------------------------------------- scenario E

/// Scenario E (Fixture chung): `Users API` generated from `MOCK_USERS`; `List users`
/// with query `page=1` and example `page 1`; `Create user` with example `201 Created`;
/// request `Health` (not linked) `GET {{baseUrl}}/health` with headers `X-Probe: on`,
/// `Authorization: Bearer x` and example `up`, all saved from a local fixture server.
struct E {
    fx: Fx,
    health: Id,
    up: Id,
}

async fn scenario_e() -> E {
    Box::pin(build_e()).await
}

async fn build_e() -> E {
    let fx = fx().await;
    let e = &fx.engine;
    let plan = e.spec_sync_preview(USERS, None).await.unwrap();
    let keys = (plan.added.iter().map(|a| a.key.clone()))
        .chain(plan.updated.iter().map(|u| u.key.clone()))
        .chain(plan.moved.iter().map(|m| m.key.clone()))
        .collect();
    let vars = e.environments().await.unwrap().revision;
    e.spec_sync_commit(plan.id, keys, vec![], vars)
        .await
        .unwrap();
    let base = fixture_server().await;
    let collection = fx.id("Users API").await;
    let c = e.item_config(collection).await.unwrap();
    let mut variables: Vec<Variable> = c.variables;
    variables.retain(|v| v.key != "baseUrl");
    variables.push(
        serde_json::from_value(serde_json::json!({"key": "baseUrl", "value": base})).unwrap(),
    );
    e.set_item_config(collection, variables, c.headers, c.auth, c.revision)
        .await
        .unwrap();
    let (list, create) = (fx.id("List users").await, fx.id("Create user").await);
    e.edit_request(list, RequestEdit::Params(vec![kv("page", "1")]))
        .await
        .unwrap();
    e.save_request(list).await.unwrap();
    let (health, _) = e
        .create_request(
            ParentRef::Collection(collection),
            "Health",
            None,
            RequestKind::Http,
        )
        .await
        .unwrap();
    e.edit_request(health, RequestEdit::Url("{{baseUrl}}/health".into()))
        .await
        .unwrap();
    let headers = vec![kv("X-Probe", "on"), kv("Authorization", "Bearer x")];
    e.edit_request(health, RequestEdit::Headers(headers))
        .await
        .unwrap();
    e.save_request(health).await.unwrap();
    fx.save_example(list, "page 1").await;
    fx.save_example(create, "201 Created").await;
    let up = fx.save_example(health, "up").await;
    E { fx, health, up }
}

/// `GET /users` → `[{"id":1,"name":"Page One"}]`, `POST /users` → 201
/// `{"id":9,"name":"Saved"}`, `GET /health` → `text/plain` `ok`, else `text/plain` `probe`.
async fn fixture_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(fixture_reply(stream));
        }
    });
    base
}

async fn fixture_reply(mut stream: TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut first = head.split(' ');
    let method = first.next().unwrap_or_default();
    let path = (first.next().unwrap_or_default().split('?').next()).unwrap_or_default();
    let (status, ctype, body) = match (method, path) {
        ("GET", "/users") => (
            "200 OK",
            "application/json",
            r#"[{"id":1,"name":"Page One"}]"#,
        ),
        ("POST", "/users") => (
            "201 Created",
            "application/json",
            r#"{"id":9,"name":"Saved"}"#,
        ),
        ("GET", "/health") => ("200 OK", "text/plain", "ok"),
        _ => ("200 OK", "text/plain", "probe"),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
    let _ = stream.shutdown().await;
}

// ---------------------------------------------------------------- raw HTTP client

/// One `Connection: close` exchange; `body` is every byte after the head.
struct Reply {
    status: u16,
    body: Vec<u8>,
}

async fn get(port: u16, target: &str, headers: &[(&str, &str)]) -> Reply {
    let mut req = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("Connection: close\r\n\r\n");
    let raw = timeout(EXCHANGE, async {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        raw
    })
    .await
    .expect("reply in time");
    let split = (raw.windows(4).position(|w| w == b"\r\n\r\n")).expect("a reply head");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Reply {
        status,
        body: raw[split + 4..].to_vec(),
    }
}

// ---------------------------------------------------------------- AC-16

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_outside_write_reloads_the_table() {
    let (fx, info) = running().await;
    let mut rx = fx.engine.subscribe_mocks();
    fx.put(MOCK_USERS_V2);
    // "`eventually` (≤ 2 s) `GET /v1/pets` 200 `[{"id":1,"name":"Rex"}]`"
    let r = pets_served(info.port)
        .await
        .expect("pets not served in 2 s");
    assert_eq!(r.body, br#"[{"id":1,"name":"Rex"}]"#);
    // "nhận `Changed {operations: 6, error: None}`"
    changed_where(&mut rx, info.id, |i| i.operations == 6 && i.error.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_spec_save_of_the_app_reloads_too() {
    let (fx, info) = running().await;
    let mut specs = fx.engine.subscribe_specs();
    let mut rx = fx.engine.subscribe_mocks();
    fx.engine
        .spec_save(USERS, MOCK_USERS_V2, None)
        .await
        .unwrap();
    // "`Engine::spec_save(...)` → nạp lại ≤ 2 s"
    assert!(pets_served(info.port).await.is_some(), "no reload in 2 s");
    changed_where(&mut rx, info.id, |i| i.operations == 6 && i.error.is_none()).await;
    // "(không có `spec://changed` cho lần ghi đó)"
    sleep(Duration::from_millis(500)).await;
    while let Ok(c) = specs.try_recv() {
        assert_ne!(c.path, USERS, "spec://changed for the app's own save");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_broken_spec_keeps_the_old_table_then_recovers() {
    let (fx, info) = running().await;
    let mut rx = fx.engine.subscribe_mocks();
    fx.put(MOCK_USERS_BROKEN);
    // "`Changed.error.code == "spec.syntax"`"
    let broken = changed_where(&mut rx, info.id, |i| i.error.is_some()).await;
    assert_eq!(broken.error.unwrap().code, "spec.syntax");
    // "ghi `MOCK_USERS_BROKEN` → `GET /v1/users` vẫn 200"
    assert_eq!(get(info.port, "/v1/users", &[]).await.status, 200);
    // "ghi lại `MOCK_USERS` → `Changed.error == None`"
    fx.put(MOCK_USERS);
    let fixed = changed_where(&mut rx, info.id, |i| i.error.is_none()).await;
    assert_eq!(fixed.operations, info.operations);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_deleted_spec_keeps_the_old_table() {
    let (fx, info) = running().await;
    let mut rx = fx.engine.subscribe_mocks();
    std::fs::remove_file(fx.root.join(USERS)).unwrap();
    // "`Changed.error.code == "spec.not_found"`"
    let gone = changed_where(&mut rx, info.id, |i| i.error.is_some()).await;
    assert_eq!(gone.error.unwrap().code, "spec.not_found");
    // "xoá `specs/users.yaml` → bảng cũ vẫn đáp"
    assert_eq!(get(info.port, "/v1/users", &[]).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_example_delete_and_save_update_the_examples() {
    let e = scenario_e().await;
    let fx = &e.fx;
    let info = fx.start().await;
    assert_eq!(info.examples, 3, "{:?}", info.warnings);
    let port = info.port;
    let probe = [("X-Probe", "on")];
    assert_eq!(get(port, "/v1/health", &probe).await.status, 200);
    let mut rx = fx.engine.subscribe_mocks();
    // "`example_delete` example `up` (ghi của chính engine, không `WorkspaceEvent`) →
    // `Changed.examples` 3 → 2, `GET /v1/health` + header → 404"
    fx.engine.example_delete(e.up).await.unwrap();
    changed_where(&mut rx, info.id, |i| i.examples == 2).await;
    assert_eq!(get(port, "/v1/health", &probe).await.status, 404);
    // "rồi `example_save` lại `up` → `Changed.examples` 2 → 3, `GET /v1/health` +
    // header → 200"
    fx.save_example(e.health, "up").await;
    changed_where(&mut rx, info.id, |i| i.examples == 3).await;
    assert_eq!(get(port, "/v1/health", &probe).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_burst_of_renames_serves_the_last_content() {
    let (fx, info) = running().await;
    // "5 nội dung (cuối là `MOCK_USERS_V2`) chuẩn bị ngoài workspace"
    let prepared: Vec<PathBuf> = (0..5)
        .map(|i| {
            let text = if i == 4 {
                MOCK_USERS_V2.to_string()
            } else {
                format!("{MOCK_USERS}# write {i}\n")
            };
            let p = fx.staging.join(format!("v{i}.yaml"));
            std::fs::write(&p, text).unwrap();
            p
        })
        .collect();
    // "rồi `fs::rename` vào `specs/users.yaml` trong một vòng chặt"
    for p in &prepared {
        std::fs::rename(p, fx.root.join(USERS)).unwrap();
    }
    // "cuối cùng `GET /v1/pets` 200"
    assert!(
        pets_served(info.port).await.is_some(),
        "last write not served"
    );
}

// ---------------------------------------------------------------- AC-17

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_dropping_the_engine_releases_the_port() {
    let (fx, info) = running().await;
    // "mock đã reload một lần"
    fx.put(MOCK_USERS_V2);
    assert!(pets_served(info.port).await.is_some(), "no reload");
    // "thả mọi `Arc<Engine>` → kết nối tới cổng bị từ chối ≤ 2 s"
    drop(fx);
    assert!(
        refused(info.port).await,
        "port open after the engine was dropped"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_stop_all_stops_every_mock() {
    let fx = fx().await;
    let (a, b) = (fx.start().await, fx.start().await);
    // "hai mock chạy; `mock_stop_all()` → `mock_list() == []`"
    fx.engine.mock_stop_all();
    assert_eq!(fx.engine.mock_list(), vec![]);
    // "cả hai cổng bị từ chối ≤ 2 s"
    assert!(refused(a.port).await, "port a open");
    assert!(refused(b.port).await, "port b open");
}

// The last API Design window closes (`mock_stop_all`) while a start is
// still building its table: that mock does not run unseen.
#[tokio::test(flavor = "multi_thread")]
async fn stop_all_during_a_start_leaves_no_mock_running() {
    let fx = fx().await;
    let mut start = Box::pin(fx.engine.mock_start(def()));
    // One poll: the start is now waiting for its table.
    let first = std::future::poll_fn(|cx| Poll::Ready(start.as_mut().poll(cx))).await;
    assert!(first.is_pending(), "{first:?}");
    fx.engine.mock_stop_all();
    let info = start.await.unwrap();
    assert!(!info.running, "{info:?}");
    assert_eq!(fx.engine.mock_list(), vec![]);
    assert!(refused(info.port).await, "port open");
}
