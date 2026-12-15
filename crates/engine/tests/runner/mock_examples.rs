//! Saved examples as mock routes (scenario E) and the demo where the collection generated
//! from a spec calls that spec's mock through the engine's send pipeline.
//!
//! Clause map:
//! - AC-19.a: spec source of scenario E → `operations 5`, `examples 3`
//! - AC-19.b: `page 1` and `201 Created` answer their routes; hit source and operation
//! - AC-19.c: `up` needs `X-Probe: on`, not `Authorization`; hit `operation null`
//! - AC-19.d: collection source, `MockDef.collection`, unknown collection id
//! - AC-19.e: an example body over `MOCK_EXAMPLE_LIMIT` is skipped with a warning
//! - AC-19.f: disabled, templated, auto and sensitive values are no constraints
//! - AC-19.g: the mock's CORS header and framing win over the example's headers
//! - refused bodies: a `../` path, an absolute path, a symlink out of the workspace and
//!   a FIFO are skipped as `unreadable`; the mock starts, other routes answer
//! - AC-20.a: the generated collection calls the mock
//! - AC-20.b: `mock_traffic` holds both calls

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, Engine, EngineShared, MemoryStore, SecretStore, SharedOptions,
};
use sendrook_model::{
    ExampleBody, Id, KeyValue, MOCK_EXAMPLE_LIMIT, MockDef, MockHit, MockHitSource, MockInfo,
    MockKnobs, MockSource, NewItem, ParentRef, RequestEdit, RequestKind, ResponseRef, TextMode,
    TreeNode, Variable, WorkspaceTemplate,
};
use sendrook_spec::fixture::MOCK_USERS;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, sleep, timeout};

const USERS: &str = "specs/users.yaml";
/// Upper bound of awaited traffic records and of one raw HTTP exchange.
const WAIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- workspace

struct Fx {
    _tmp: TempDir,
    _data: TempDir,
    root: PathBuf,
    engine: Engine,
}

/// A trusted workspace with `specs/users.yaml` = `MOCK_USERS` and its generated
/// collection `Users API` (every key of the sync preview committed).
async fn users_api() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap().join("mock-api");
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
    let plan = engine.spec_sync_preview(USERS, None).await.unwrap();
    let keys = (plan.added.iter().map(|a| a.key.clone()))
        .chain(plan.updated.iter().map(|u| u.key.clone()))
        .chain(plan.moved.iter().map(|m| m.key.clone()))
        .collect();
    let vars = engine.environments().await.unwrap().revision;
    engine
        .spec_sync_commit(plan.id, keys, vec![], vars)
        .await
        .unwrap();
    Fx {
        _tmp: tmp,
        _data: data,
        root,
        engine,
    }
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

fn off(key: &str, value: &str) -> KeyValue {
    KeyValue {
        enabled: false,
        ..kv(key, value)
    }
}

fn spec_def() -> MockDef {
    def(MockSource::Spec { path: USERS.into() })
}

fn def(source: MockSource) -> MockDef {
    MockDef {
        id: Id::new(),
        name: "Users mock".into(),
        source,
        port: 0,
        knobs: MockKnobs::default(),
        seed: None,
        collection: None,
    }
}

fn example(name: &str) -> MockHitSource {
    MockHitSource::Example { name: name.into() }
}

impl Fx {
    async fn id(&self, name: &str) -> Id {
        let tree = self.engine.tree().await.unwrap();
        node(&tree.nodes, name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .id
    }

    async fn set_var(&self, id: Id, key: &str, value: &str) {
        let c = self.engine.item_config(id).await.unwrap();
        let mut variables: Vec<Variable> =
            c.variables.into_iter().filter(|v| v.key != key).collect();
        variables
            .push(serde_json::from_value(serde_json::json!({"key": key, "value": value})).unwrap());
        self.engine
            .set_item_config(id, variables, c.headers, c.auth, c.revision)
            .await
            .unwrap();
    }

    async fn start(&self, d: MockDef) -> MockInfo {
        Box::pin(self.engine.mock_start(d))
            .await
            .unwrap_or_else(|e| panic!("mock_start: {} {:?}", e.code(), e.args()))
    }

    /// `mock_traffic(id)` once it holds at least `n` hits (within `WAIT`).
    async fn hits(&self, id: Id, n: usize) -> Vec<MockHit> {
        let end = Instant::now() + WAIT;
        loop {
            let hits = self.engine.mock_traffic(id).unwrap();
            if hits.len() >= n || Instant::now() >= end {
                return hits;
            }
            sleep(Duration::from_millis(20)).await;
        }
    }

    /// Sends `request` in a fresh tab: the view's status and the tab id.
    async fn send(&self, request: Id) -> (u16, String) {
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
        (view.status, tab)
    }

    async fn body_text(&self, tab: &str) -> String {
        let page = self.engine.response_text(tab, TextMode::Raw, 0, 1000).await;
        page.unwrap().lines.join("\n")
    }

    /// Sends `request` once and saves the response as example `name`.
    async fn save_example(&self, request: Id, name: &str) {
        let tab = Id::new().to_string();
        let view = Box::pin(self.engine.send_for_tab(
            &tab,
            request,
            Default::default(),
            CancellationToken::new(),
        ))
        .await
        .unwrap()
        .expect("unexpected cancel");
        let snapshot = ResponseRef::Snapshot {
            id: view.snapshot_id,
        };
        self.engine
            .example_save(request, snapshot, name.into(), false)
            .await
            .unwrap();
    }

    /// A saved `GET` request `name` with `url`, `params`, `headers` under `parent`.
    async fn add_request(
        &self,
        parent: Id,
        name: &str,
        url: &str,
        params: Vec<KeyValue>,
        headers: Vec<KeyValue>,
    ) -> Id {
        let e = &self.engine;
        let (id, _) = e
            .create_request(ParentRef::Collection(parent), name, None, RequestKind::Http)
            .await
            .unwrap();
        e.edit_request(id, RequestEdit::Url(url.into()))
            .await
            .unwrap();
        e.edit_request(id, RequestEdit::Params(params))
            .await
            .unwrap();
        e.edit_request(id, RequestEdit::Headers(headers))
            .await
            .unwrap();
        e.save_request(id).await.unwrap();
        id
    }
}

// ---------------------------------------------------------------- scenario E

/// Scenario E (Fixture chung): `Users API` from `MOCK_USERS`; `List users` with query
/// `page=1` and example `page 1`; `Create user` with example `201 Created`; request
/// `Health` (not linked) `GET {{baseUrl}}/health` with headers `X-Probe: on`,
/// `Authorization: Bearer x` and example `up`. Examples are saved from a local fixture
/// server; `base` is its URL.
struct E {
    fx: Fx,
    base: String,
    collection: Id,
}

async fn scenario_e() -> E {
    Box::pin(build_e()).await
}

async fn build_e() -> E {
    let fx = users_api().await;
    let base = fixture_server().await;
    let collection = fx.id("Users API").await;
    fx.set_var(collection, "baseUrl", &base).await;
    let (list, create) = (fx.id("List users").await, fx.id("Create user").await);
    fx.engine
        .edit_request(list, RequestEdit::Params(vec![kv("page", "1")]))
        .await
        .unwrap();
    fx.engine.save_request(list).await.unwrap();
    let headers = vec![kv("X-Probe", "on"), kv("Authorization", "Bearer x")];
    let health = fx
        .add_request(collection, "Health", "{{baseUrl}}/health", vec![], headers)
        .await;
    fx.save_example(list, "page 1").await;
    fx.save_example(create, "201 Created").await;
    fx.save_example(health, "up").await;
    E {
        fx,
        base,
        collection,
    }
}

impl E {
    /// A new collection `name` (not linked) whose `baseUrl` is the fixture server.
    async fn add_collection(&self, name: &str) -> Id {
        let (id, _) = (self.fx.engine)
            .create_item(ParentRef::Workspace, NewItem::Collection, name, None)
            .await
            .unwrap();
        self.fx.set_var(id, "baseUrl", &self.base).await;
        id
    }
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
    let path = first
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default();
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

/// One response read to the end of a `Connection: close` exchange; `body` is every
/// byte after the head, so the mock's own framing decides what arrives.
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn all(&self, name: &str) -> Vec<&str> {
        (self.headers.iter())
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

async fn http(port: u16, method: &str, target: &str, headers: &[(&str, &str)]) -> Reply {
    let mut req = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if method == "POST" {
        req.push_str("Content-Length: 0\r\n");
    }
    req.push_str("Connection: close\r\n\r\n");
    let raw = timeout(WAIT, async {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        raw
    })
    .await
    .expect("reply in time");
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a reply head");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Reply {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

async fn get(port: u16, target: &str, headers: &[(&str, &str)]) -> Reply {
    http(port, "GET", target, headers).await
}

// ---------------------------------------------------------------- AC-19

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_spec_source_counts_operations_and_linked_examples() {
    let e = scenario_e().await;
    let info = e.fx.start(spec_def()).await;
    // "nguồn spec kịch bản E → `operations 5`, `examples 3`"
    assert_eq!(
        (info.operations, info.examples),
        (5, 3),
        "{:?}",
        info.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_b_saved_examples_answer_their_routes() {
    let e = scenario_e().await;
    let info = e.fx.start(spec_def()).await;
    // "`GET /v1/users?page=1` → body `[{"id":1,"name":"Page One"}]`"
    let page = get(info.port, "/v1/users?page=1", &[]).await;
    assert_eq!(page.status, 200);
    assert_eq!(page.body, br#"[{"id":1,"name":"Page One"}]"#);
    // "`POST /v1/users` → 201 `{"id":9,"name":"Saved"}`"
    let created = http(info.port, "POST", "/v1/users", &[]).await;
    assert_eq!(created.status, 201);
    assert_eq!(created.body, br#"{"id":9,"name":"Saved"}"#);
    // "hit `source example "page 1"`, `operation "GET /users"`"; `operation` =
    // `RequestLink.operation`
    let hits = e.fx.hits(info.id, 2).await;
    let seen: Vec<_> = hits
        .iter()
        .map(|h| (h.source.clone(), h.operation.as_deref()))
        .collect();
    assert_eq!(
        seen,
        vec![
            (example("page 1"), Some("GET /users")),
            (example("201 Created"), Some("POST /users")),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_c_unlinked_example_needs_its_header_not_authorization() {
    let e = scenario_e().await;
    let info = e.fx.start(spec_def()).await;
    // "`GET /v1/health` + `X-Probe: on` → 200 `text/plain` `ok`, hit `operation null`"
    let up = get(info.port, "/v1/health", &[("X-Probe", "on")]).await;
    assert_eq!(up.status, 200);
    assert_eq!(up.all("content-type"), vec!["text/plain"]);
    assert_eq!(up.body, b"ok");
    let hit = &e.fx.hits(info.id, 1).await[0];
    assert_eq!(
        (&hit.source, hit.operation.as_deref()),
        (&example("up"), None)
    );
    // "không header (có `Authorization`) → 404"
    let auth = get(info.port, "/v1/health", &[("Authorization", "Bearer x")]).await;
    assert_eq!(auth.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_collection_source_and_collection_override() {
    let e = scenario_e().await;
    // "nguồn `Collection {id}` → `operations 0`, `examples 3`, `GET /users/42` → 404"
    let only =
        e.fx.start(def(MockSource::Collection { id: e.collection }))
            .await;
    assert_eq!((only.operations, only.examples), (0, 3));
    assert_eq!(get(only.port, "/users/42", &[]).await.status, 404);
    // "`MockDef.collection: Some(<collection khác có 1 example>)` → `examples 1`"
    let other = e.add_collection("Other").await;
    let one =
        e.fx.add_request(other, "One", "{{baseUrl}}/one", vec![], vec![])
            .await;
    e.fx.save_example(one, "one").await;
    let mut d = spec_def();
    d.collection = Some(other);
    let info = e.fx.start(d).await;
    assert_eq!((info.operations, info.examples), (5, 1));
    // PLAN: "`collection: Some(id)` → collection đó (id lạ → `engine.not_found {id}`)"
    let unknown = Id::new();
    let mut d = spec_def();
    d.collection = Some(unknown);
    let err = Box::pin(e.fx.engine.mock_start(d)).await.unwrap_err();
    assert_eq!(err.code(), "engine.not_found");
    let want = BTreeMap::from([("id".to_owned(), unknown.to_string())]);
    assert_eq!(err.args(), want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_oversized_example_body_is_skipped_with_a_warning() {
    let e = scenario_e().await;
    let ws = sendrook_workspace::open(&e.fx.root).unwrap().workspace;
    let created = (ws.examples.values())
        .find(|x| x.name == "201 Created")
        .expect("example 201 Created");
    let ExampleBody::File { path } = &created.response.body;
    let limit = usize::try_from(MOCK_EXAMPLE_LIMIT).unwrap();
    std::fs::write(e.fx.root.join(path), vec![b'x'; limit + 1]).unwrap();
    let info = e.fx.start(spec_def()).await;
    // "`warnings` có `mock.example_skipped {name, reason: "too_large"}`"
    let skipped: Vec<_> = (info.warnings.iter())
        .filter(|w| w.code == "mock.example_skipped")
        .map(|w| w.args.clone())
        .collect();
    let want = BTreeMap::from([
        ("name".to_owned(), "201 Created".to_owned()),
        ("reason".to_owned(), "too_large".to_owned()),
    ]);
    assert_eq!(skipped, vec![want]);
    // "`examples` không tính nó, route khác vẫn đáp"
    assert_eq!(info.examples, 2);
    let page = get(info.port, "/v1/users?page=1", &[]).await;
    assert_eq!(page.body, br#"[{"id":1,"name":"Page One"}]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_f_disabled_templated_auto_and_sensitive_values_are_no_constraints() {
    let e = scenario_e().await;
    let loose = e.add_collection("Loose").await;
    e.fx.set_var(loose, "x", "1").await;
    // "query tắt, giá trị chứa `{{`, header tự sinh, `Authorization` → không thành ràng buộc"
    let params = vec![off("page", "1"), kv("q", "{{x}}")];
    let headers = vec![
        off("X-Off", "1"),
        kv("X-Var", "{{x}}"),
        kv("User-Agent", "probe/1"),
        kv("Authorization", "Bearer x"),
    ];
    let req =
        e.fx.add_request(loose, "Loose", "{{baseUrl}}/loose", params, headers)
            .await;
    e.fx.save_example(req, "loose").await;
    let info = e.fx.start(def(MockSource::Collection { id: loose })).await;
    // "(request chỉ có những thứ đó khớp không cần chúng)"
    let r = get(info.port, "/loose", &[]).await;
    assert_eq!((r.status, r.body.as_slice()), (200, b"probe".as_slice()));
    assert_eq!(e.fx.hits(info.id, 1).await[0].source, example("loose"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_g_cors_header_of_the_mock_wins_and_framing_is_the_mocks() {
    let e = scenario_e().await;
    // "example `up` lưu thêm response header `Access-Control-Allow-Origin: https://x.test`
    // và `Content-Length: 999`"
    let mut opened = sendrook_workspace::open(&e.fx.root).unwrap();
    let up = (opened.workspace.examples.values_mut())
        .find(|x| x.name == "up")
        .expect("example up");
    let headers = &mut up.response.headers;
    headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-length"));
    headers.push((
        "Access-Control-Allow-Origin".into(),
        "https://x.test".into(),
    ));
    headers.push(("Content-Length".into(), "999".into()));
    sendrook_workspace::save(&opened.workspace, &e.fx.root, &mut opened.file_index).unwrap();
    e.fx.engine.open_workspace(&e.fx.root).await.unwrap();
    let info = e.fx.start(spec_def()).await;
    let r = get(info.port, "/v1/health", &[("X-Probe", "on")]).await;
    // "trả lời HTTP có đúng một `Access-Control-Allow-Origin` = `*`, body `ok` đọc trọn
    // (framing của mock, không của example)"
    assert_eq!(r.status, 200);
    assert_eq!(r.all("access-control-allow-origin"), vec!["*"]);
    assert_eq!(r.all("content-length"), vec!["2"]);
    assert_eq!(r.body, b"ok");
}

// ------------------------------------------------- refused example bodies

/// Points the body of example `201 Created` at `path` in its YAML file (a save would
/// rewrite it to the sidecar) and reopens the workspace.
async fn set_created_body(e: &E, path: &str) {
    let ws = sendrook_workspace::open(&e.fx.root).unwrap().workspace;
    let created = (ws.examples.values())
        .find(|x| x.name == "201 Created")
        .expect("example 201 Created");
    let ExampleBody::File { path: rel } = &created.response.body;
    let yaml = e.fx.root.join(rel.replace(".example.body", ".example.yaml"));
    let text = std::fs::read_to_string(&yaml).unwrap();
    assert!(text.contains(rel.as_str()), "{} names {rel}", yaml.display());
    std::fs::write(&yaml, text.replace(rel.as_str(), path)).unwrap();
    e.fx.engine.open_workspace(&e.fx.root).await.unwrap();
    let ws = sendrook_workspace::open(&e.fx.root).unwrap().workspace;
    let created = (ws.examples.values())
        .find(|x| x.name == "201 Created")
        .expect("example 201 Created");
    assert_eq!(created.response.body, ExampleBody::File { path: path.into() });
}

/// The absolute path of the body file of example `201 Created`.
fn created_body(e: &E) -> PathBuf {
    let ws = sendrook_workspace::open(&e.fx.root).unwrap().workspace;
    let created = (ws.examples.values())
        .find(|x| x.name == "201 Created")
        .expect("example 201 Created");
    let ExampleBody::File { path } = &created.response.body;
    e.fx.root.join(path)
}

/// A file outside the workspace root holding `secret`.
fn outside_file(e: &E) -> PathBuf {
    let outside = e.fx.root.parent().unwrap().join("outside.json");
    std::fs::write(&outside, br#"{"secret":true}"#).unwrap();
    outside
}

/// The mock still starts, skips `201 Created` as `unreadable`, and the other routes answer.
async fn assert_created_unreadable(e: &E) {
    let info = e.fx.start(spec_def()).await;
    let skipped: Vec<_> = (info.warnings.iter())
        .filter(|w| w.code == "mock.example_skipped")
        .map(|w| w.args.clone())
        .collect();
    let want = BTreeMap::from([
        ("name".to_owned(), "201 Created".to_owned()),
        ("reason".to_owned(), "unreadable".to_owned()),
    ]);
    assert_eq!(skipped, vec![want]);
    assert_eq!(info.examples, 2);
    let page = get(info.port, "/v1/users?page=1", &[]).await;
    assert_eq!(page.body, br#"[{"id":1,"name":"Page One"}]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn example_body_path_climbing_out_is_refused() {
    let e = scenario_e().await;
    outside_file(&e);
    set_created_body(&e, "../outside.json").await;
    assert_created_unreadable(&e).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn example_body_absolute_path_is_refused() {
    let e = scenario_e().await;
    let outside = outside_file(&e);
    set_created_body(&e, outside.to_str().unwrap()).await;
    assert_created_unreadable(&e).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn example_body_symlink_out_of_the_workspace_is_refused() {
    let e = scenario_e().await;
    let outside = outside_file(&e);
    let body = created_body(&e);
    std::fs::remove_file(&body).unwrap();
    std::os::unix::fs::symlink(&outside, &body).unwrap();
    assert_created_unreadable(&e).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn example_body_fifo_is_refused_without_hanging() {
    let e = scenario_e().await;
    let body = created_body(&e);
    std::fs::remove_file(&body).unwrap();
    let status = std::process::Command::new("mkfifo")
        .arg(&body)
        .status()
        .unwrap();
    assert!(status.success(), "mkfifo {}", body.display());
    if timeout(WAIT, assert_created_unreadable(&e)).await.is_err() {
        // Release a reader blocked on the FIFO so the runtime can shut down.
        drop(std::fs::OpenOptions::new().write(true).open(&body));
        panic!("mock_start blocked reading a FIFO example body");
    }
}

// ---------------------------------------------------------------- AC-20

/// The demo: mock of `MOCK_USERS`, `baseUrl` of the generated collection = `<url>/v1`,
/// `List users` then `Create user` sent through the engine.
async fn demo() -> (Fx, Id, (u16, String), (u16, String)) {
    let fx = users_api().await;
    let info = fx.start(spec_def()).await;
    let collection = fx.id("Users API").await;
    fx.set_var(collection, "baseUrl", &format!("{}/v1", info.url))
        .await;
    // AR-04: the request is built and sent by the engine, not by a frontend.
    let (status, tab) = fx.send(fx.id("List users").await).await;
    let list = (status, fx.body_text(&tab).await);
    let (status, tab) = fx.send(fx.id("Create user").await).await;
    let create = (status, fx.body_text(&tab).await);
    (fx, info.id, list, create)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_generated_collection_calls_the_mock() {
    let (_fx, _id, list, create) = Box::pin(demo()).await;
    // "`List users` → 200 `[{"id":1,"name":"Ada"}]`; `Create user` → 201 `{"id":7,"name":"Ada"}`"
    assert_eq!(list, (200, r#"[{"id":1,"name":"Ada"}]"#.to_owned()));
    assert_eq!(create, (201, r#"{"id":7,"name":"Ada"}"#.to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_mock_traffic_has_both_calls() {
    let (fx, id, _list, _create) = Box::pin(demo()).await;
    // "`mock_traffic` có đúng 2 hit, `operation` `"GET /users"`, `"POST /users"`, status 200, 201"
    let hits = fx.hits(id, 2).await;
    let seen: Vec<_> = hits
        .iter()
        .map(|h| (h.operation.as_deref(), h.status))
        .collect();
    assert_eq!(
        seen,
        vec![(Some("GET /users"), 200), (Some("POST /users"), 201)]
    );
}
