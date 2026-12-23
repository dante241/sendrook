//! A spec mock over real HTTP: `mock_start` / `mock_list` / `mock_stop`, start errors,
//! the loopback-only bind and the CORS layer.
//!
//! Clause map:
//! - AC-09.a: every answer carries `Access-Control-Allow-Origin: *`, `Access-Control-Expose-Headers: *`
//! - AC-09.b: a preflight answers 204 with the allow headers
//! - AC-10.a: `mock_start` of `MOCK_USERS` on port 0 returns a running `MockInfo`
//! - AC-10.b: `GET /v1/users` through `sendrook_http` → 200 and the example body
//! - AC-10.c: keep-alive and a chunked request body
//! - AC-10.d: `mock_list` has the running mock
//! - AC-10.e: `mock_stop` frees the port; a second stop → `false`
//! - AC-11.a: a taken port → `mock.port_in_use {port}`
//! - AC-11.b: the same id twice → `mock.already_running {id}`
//! - AC-11.c: knobs out of range → `mock.invalid_knobs {field}`
//! - AC-11.d: spec errors `spec.not_found`, `spec.syntax`, `spec.version_unsupported`
//! - AC-11.e: a spec with a lint error still serves
//! - AC-12.a: the url is `http://127.0.0.1:<port>`, no `host` key in `MockDef`/`MockInfo`

use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_http::{Outcome, SendOptions};
use sendrook_model::{
    Id, MockDef, MockInfo, MockKnobs, MockSource, RequestSettings, ResolvedBody, ResolvedRequest,
    ResponseBody, WorkspaceTemplate,
};
use sendrook_spec::fixture::{MOCK_USERS, MOCK_USERS_BROKEN, PETS_SWAGGER2, USERS_SPEC};
use sendrook_storage::{MemoryStore, SecretStore};
use tempfile::TempDir;
use tokio::net::TcpStream;

use sendrook_mock::Mocks;

use crate::support::mock::{Conn, USERS, exchange, loopback_port, mocks_of, raw_request, refused};

// ---------------------------------------------------------------- fixture

struct Fx {
    _tmp: TempDir,
    _data: TempDir,
    engine: Engine,
    mocks: Arc<Mocks>,
}

/// A new trusted workspace `mock-api` with `specs` (path, text) written to disk.
async fn fx(specs: &[(&str, &str)]) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(tmp.path()).unwrap().join("mock-api");
    let store = Arc::new(MemoryStore::default());
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store as Arc<dyn SecretStore>,
        )),
        settings_path: Some(data.path().join("settings.json")),
        data_dir: Some(data.path().to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    engine
        .create_workspace(&root, "mock-api", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    for (path, text) in specs {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    Fx {
        _tmp: tmp,
        _data: data,
        mocks: mocks_of(&engine),
        engine,
    }
}

fn def(path: &str, port: u16, knobs: MockKnobs) -> MockDef {
    MockDef {
        id: Id::new(),
        name: "Users API mock".into(),
        source: MockSource::Spec { path: path.into() },
        port,
        knobs,
        seed: None,
        collection: None,
    }
}

impl Fx {
    async fn start(&self, d: MockDef) -> MockInfo {
        Box::pin(self.mocks.mock_start(&self.engine, d))
            .await
            .unwrap_or_else(|e| panic!("mock_start: {} {e}", e.code()))
    }

    async fn start_err(&self, d: MockDef) -> EngineError {
        match Box::pin(self.mocks.mock_start(&self.engine, d)).await {
            Ok(info) => panic!("mock_start = Ok({info:?}), want an error"),
            Err(e) => e,
        }
    }
}

// ---------------------------------------------------------------- raw HTTP/1.1

/// A keep-alive `GET` request with `extra` headers.
fn get(port: u16, path: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    raw_request(port, "GET", path, extra, None, false)
}

/// A keep-alive `OPTIONS` request with `extra` headers.
fn options(port: u16, path: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    raw_request(port, "OPTIONS", path, extra, None, false)
}

fn resolved_get(url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

// ---------------------------------------------------------------- AC-09

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_every_answer_has_the_cors_headers() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let info = fx.start(def(USERS, 0, MockKnobs::default())).await;
    let ok = exchange(info.port, &get(info.port, "/v1/users", &[])).await;
    let nope = exchange(info.port, &get(info.port, "/v1/nope", &[])).await;
    assert_eq!(ok.status, 200);
    assert_eq!(nope.status, 404);
    for reply in [&ok, &nope] {
        // "mọi trả lời có `Access-Control-Allow-Origin: *` và `Access-Control-Expose-Headers: *`"
        assert_eq!(reply.header("access-control-allow-origin"), Some("*"));
        assert_eq!(reply.header("access-control-expose-headers"), Some("*"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_preflight_answers_204_with_allow_headers() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let info = fx.start(def(USERS, 0, MockKnobs::default())).await;
    let port = info.port;
    let with = exchange(
        port,
        &options(
            port,
            "/v1/users",
            &[
                ("Origin", "http://localhost:5173"),
                ("Access-Control-Request-Method", "POST"),
                ("Access-Control-Request-Headers", "x-tenant"),
            ],
        ),
    )
    .await;
    // "preflight ... → 204, `Access-Control-Allow-Methods: GET, POST, PUT, PATCH, DELETE,
    // HEAD, OPTIONS`, `Access-Control-Allow-Headers: x-tenant`, `Access-Control-Max-Age: 600`"
    assert_eq!(with.status, 204);
    assert_eq!(
        with.header("access-control-allow-methods"),
        Some("GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS")
    );
    assert_eq!(
        with.header("access-control-allow-headers"),
        Some("x-tenant")
    );
    assert_eq!(with.header("access-control-max-age"), Some("600"));
    assert_eq!(with.header("access-control-allow-origin"), Some("*"));
    // "thiếu `Access-Control-Request-Headers` → `Access-Control-Allow-Headers: *`"
    let without = exchange(
        port,
        &options(
            port,
            "/v1/users",
            &[("Access-Control-Request-Method", "POST")],
        ),
    )
    .await;
    assert_eq!(without.status, 204);
    assert_eq!(without.header("access-control-allow-headers"), Some("*"));
}

// ---------------------------------------------------------------- AC-10

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_start_returns_a_running_info() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let d = def(USERS, 0, MockKnobs::default());
    let info = fx.start(d.clone()).await;
    // "`MockInfo {running: true, port > 0, url: "http://127.0.0.1:<port>", operations: 5,
    // examples: 0, error: None, warnings: []}`"
    assert_eq!(info.id, d.id);
    assert_eq!(info.name, d.name);
    assert_eq!(info.source, d.source);
    assert!(info.running);
    assert!(info.port > 0);
    assert_eq!(loopback_port(&info.url), Some(info.port), "{}", info.url);
    assert_eq!(info.knobs, MockKnobs::default());
    assert_eq!((info.operations, info.examples), (5, 0));
    assert_eq!(info.error, None);
    assert_eq!(info.warnings, vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_get_users_through_sendrook_http() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let info = fx.start(def(USERS, 0, MockKnobs::default())).await;
    let req = resolved_get(&format!("{}/v1/users", info.url));
    let out = sendrook_http::send(&req, &SendOptions::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("send: {} {e}", e.code()));
    let Outcome::Completed { response, .. } = out else {
        panic!("cancelled");
    };
    // "`GET <url>/v1/users` qua `sendrook_http` → 200 body `[{"id":1,"name":"Ada"}]`"
    assert_eq!(response.status, 200);
    let ResponseBody::Memory(body) = response.body else {
        panic!("body spilled to a file");
    };
    assert_eq!(body, br#"[{"id":1,"name":"Ada"}]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_keep_alive_and_chunked_request_body() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let info = fx.start(def(USERS, 0, MockKnobs::default())).await;
    let port = info.port;
    // "hai `GET` liên tiếp trên một kết nối keep-alive → cả hai 200"
    let mut conn = Conn::open(port).await;
    let one = get(port, "/v1/users", &[]);
    let first = conn.send(&one).await;
    let second = conn.send(&one).await;
    assert_eq!((first.status, second.status), (200, 200));
    assert_eq!(second.body, br#"[{"id":1,"name":"Ada"}]"#);
    // "`POST /v1/users` body chunked → 201"
    let chunked = format!(
        "POST /v1/users HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Transfer-Encoding: chunked\r\n\r\n5\r\n{{\"a\":\r\n2\r\n1}}\r\n0\r\n\r\n"
    );
    let posted = Conn::open(port).await.send(chunked.as_bytes()).await;
    assert_eq!(posted.status, 201);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_mock_list_has_the_running_mock() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let d = def(USERS, 0, MockKnobs::default());
    let info = fx.start(d.clone()).await;
    // "`mock_list()` có đúng một mục id đó `running true`"
    let list = fx.mocks.mock_list(&fx.engine);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].id, d.id);
    assert!(list[0].running);
    assert_eq!(list[0], info);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_stop_frees_the_port() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let d = def(USERS, 0, MockKnobs::default());
    let info = fx.start(d.clone()).await;
    // "`mock_stop(id)` → `true`; kết nối tới cổng bị từ chối ≤ 2 s; `mock_list() == []`;
    // `mock_stop(id)` lần hai → `false`"
    assert!(fx.mocks.mock_stop(&fx.engine, d.id).await.unwrap());
    assert!(refused(info.port).await, "port {} still open", info.port);
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    assert!(!fx.mocks.mock_stop(&fx.engine, d.id).await.unwrap());
}

// ---------------------------------------------------------------- AC-11

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_taken_port_is_port_in_use() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    // "test bind trước `127.0.0.1:<port>` rồi `mock_start` cổng đó"
    let blocker = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = blocker.local_addr().unwrap().port();
    let e = fx.start_err(def(USERS, port, MockKnobs::default())).await;
    // "→ `mock.port_in_use {port: "<port>"}`"
    assert_eq!(e.code(), "mock.port_in_use", "{e:?}");
    assert_eq!(e.args().get("port"), Some(&port.to_string()));
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_same_id_twice_is_already_running() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let d = def(USERS, 0, MockKnobs::default());
    fx.start(d.clone()).await;
    let e = fx.start_err(d.clone()).await;
    // "`mock_start` cùng `MockDef.id` khi đang chạy → `mock.already_running {id}`"
    assert_eq!(e.code(), "mock.already_running", "{e:?}");
    assert_eq!(e.args().get("id"), Some(&d.id.to_string()));
    assert_eq!(fx.mocks.mock_list(&fx.engine).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_knobs_out_of_range_are_invalid() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let knobs = |latency_ms, error_rate| MockKnobs {
        latency_ms,
        error_rate,
    };
    // "`latency_ms 60001` → `mock.invalid_knobs {field: "latency_ms"}`; `error_rate 100.5`,
    // `-1.0`, `NaN` → `{field: "error_rate"}`"
    let cases = [
        (knobs(60_001, 0.0), "latency_ms"),
        (knobs(0, 100.5), "error_rate"),
        (knobs(0, -1.0), "error_rate"),
        (knobs(0, f64::NAN), "error_rate"),
    ];
    for (k, field) in cases {
        let e = fx.start_err(def(USERS, 0, k.clone())).await;
        assert_eq!(e.code(), "mock.invalid_knobs", "{k:?}: {e:?}");
        assert_eq!(
            e.args().get("field").map(String::as_str),
            Some(field),
            "{k:?}"
        );
        assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_spec_errors_start_nothing() {
    let fx = fx(&[
        ("specs/broken.yaml", MOCK_USERS_BROKEN),
        ("specs/old.json", PETS_SWAGGER2),
    ])
    .await;
    // "`specs/missing.yaml` → `spec.not_found`; `MOCK_USERS_BROKEN` → `spec.syntax`;
    // Swagger 2.0 → `spec.version_unsupported`; sau mỗi lỗi `mock_list() == []`"
    let cases = [
        ("specs/missing.yaml", "spec.not_found"),
        ("specs/broken.yaml", "spec.syntax"),
        ("specs/old.json", "spec.version_unsupported"),
    ];
    for (path, code) in cases {
        let e = fx.start_err(def(path, 0, MockKnobs::default())).await;
        assert_eq!(e.code(), code, "{path}: {e:?}");
        assert_eq!(fx.mocks.mock_list(&fx.engine), vec![], "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_spec_with_a_lint_error_still_serves() {
    let path = "specs/users.openapi.yaml";
    let fx = fx(&[(path, USERS_SPEC)]).await;
    let info = fx.start(def(path, 0, MockKnobs::default())).await;
    assert!(info.running);
    // "`USERS_SPEC` của M9A (1 lỗi lint) → khởi động được, `GET /users` đáp"
    let reply = exchange(info.port, &get(info.port, "/users", &[])).await;
    assert_eq!(reply.status, 200);
}

// ---------------------------------------------------------------- AC-12

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_binds_loopback_only() {
    let fx = fx(&[(USERS, MOCK_USERS)]).await;
    let d = def(USERS, 0, MockKnobs::default());
    let info = fx.start(d.clone()).await;
    // "`MockInfo.url` khớp `^http://127\.0\.0\.1:\d+$`, `warnings == []`, connect
    // `127.0.0.1:<port>` thành công"
    assert_eq!(loopback_port(&info.url), Some(info.port), "{}", info.url);
    assert_eq!(info.warnings, vec![]);
    TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
    // "JSON của `MockDef`/`MockInfo` không có khoá `host` (serialize rồi kiểm khoá)"
    for json in [
        serde_json::to_value(&d).unwrap(),
        serde_json::to_value(&info).unwrap(),
    ] {
        let keys = json.as_object().unwrap();
        assert!(!keys.contains_key("host"), "{json}");
    }
}
