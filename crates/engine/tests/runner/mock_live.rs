//! Live knobs, traffic and events of a running mock over real HTTP: `mock_update`,
//! `mock_traffic`, `subscribe_mocks`, latency and error injection.
//!
//! Clause map:
//! - AC-09.c: a preflight ignores latency and error rate; `OPTIONS` without
//!   `Access-Control-Request-Method` → 405 `Allow: GET, POST`
//! - AC-13.a: `latency_ms 300` → a `GET` takes ≥ 300 ms, its hit `ms ≥ 300`
//! - AC-13.b: `error_rate 100` → 500 `mock.injected_error`
//! - AC-13.c: `error_rate 50` + `seed Some(7)` → the same status sequence on two mocks
//! - AC-13.d: `mock_stop` does not wait for a sleeping request
//! - AC-14.a/b/c/d: `mock_update` without restart, its `Changed` event and its errors
//! - AC-15.a/b/c/d/e: hits, `Traffic` order, the 200-entry ring, masked query, `Changed`

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sendrook_engine::{Engine, EngineError, EngineShared, MemoryStore, SecretStore, SharedOptions};
use sendrook_model::{
    Id, MockDef, MockEvent, MockHit, MockHitSource, MockInfo, MockKnobs, MockSource,
    WorkspaceTemplate,
};
use sendrook_spec::fixture::MOCK_USERS;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::time::{Instant, sleep, timeout};

const USERS: &str = "specs/users.yaml";
/// Upper bound of one raw HTTP exchange without latency.
const EXCHANGE: Duration = Duration::from_secs(10);
/// Upper bound of waiting for one event.
const EVENT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- fixture

struct Fx {
    _tmp: TempDir,
    _data: TempDir,
    engine: Engine,
}

/// A new trusted workspace with `MOCK_USERS` at `specs/users.yaml`.
async fn fx() -> Fx {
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
    let p = root.join(USERS);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, MOCK_USERS).unwrap();
    Fx {
        _tmp: tmp,
        _data: data,
        engine,
    }
}

fn knobs(latency_ms: u32, error_rate: f64) -> MockKnobs {
    MockKnobs {
        latency_ms,
        error_rate,
    }
}

fn def(knobs: MockKnobs, seed: Option<u64>) -> MockDef {
    MockDef {
        id: Id::new(),
        name: "Users API mock".into(),
        source: MockSource::Spec { path: USERS.into() },
        port: 0,
        knobs,
        seed,
        collection: None,
    }
}

impl Fx {
    async fn start(&self, d: MockDef) -> MockInfo {
        Box::pin(self.engine.mock_start(d))
            .await
            .unwrap_or_else(|e| panic!("mock_start: {} {e}", e.code()))
    }

    async fn update(&self, id: Id, k: MockKnobs) -> Result<MockInfo, EngineError> {
        Box::pin(self.engine.mock_update(id, k)).await
    }
}

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// `mock_traffic(id)` once it has at least `n` hits, within `EVENT`.
async fn traffic_of(engine: &Engine, id: Id, n: usize) -> Vec<MockHit> {
    let end = Instant::now() + EVENT;
    loop {
        let hits = engine.mock_traffic(id).unwrap();
        if hits.len() >= n || Instant::now() >= end {
            return hits;
        }
        sleep(Duration::from_millis(20)).await;
    }
}

/// The next `Changed` event of mock `id`, skipping every other event.
async fn next_changed(rx: &mut broadcast::Receiver<MockEvent>, id: Id) -> MockInfo {
    timeout(EVENT, async {
        loop {
            if let MockEvent::Changed { info } = rx.recv().await.unwrap()
                && info.id == id
            {
                return info;
            }
        }
    })
    .await
    .expect("a Changed event in time")
}

// ---------------------------------------------------------------- raw HTTP/1.1

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn code(&self) -> Option<String> {
        let body: serde_json::Value = serde_json::from_slice(&self.body).ok()?;
        body["code"].as_str().map(str::to_owned)
    }
}

/// One keep-alive HTTP/1.1 connection; replies are framed by `content-length` or chunked.
struct Conn {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl Conn {
    async fn open(port: u16) -> Conn {
        Conn {
            stream: TcpStream::connect(("127.0.0.1", port)).await.unwrap(),
            buf: Vec::new(),
        }
    }

    async fn send(&mut self, request: &[u8]) -> Reply {
        timeout(EXCHANGE, async {
            self.stream.write_all(request).await.unwrap();
            self.read_reply().await
        })
        .await
        .expect("reply in time")
    }

    async fn fill(&mut self) {
        let mut chunk = [0u8; 4096];
        let n = self.stream.read(&mut chunk).await.unwrap();
        assert!(n > 0, "connection closed mid reply");
        self.buf.extend_from_slice(&chunk[..n]);
    }

    async fn line(&mut self) -> String {
        loop {
            if let Some(i) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let line = String::from_utf8(self.buf[..i].to_vec()).unwrap();
                self.buf.drain(..i + 2);
                return line;
            }
            self.fill().await;
        }
    }

    async fn take(&mut self, n: usize) -> Vec<u8> {
        while self.buf.len() < n {
            self.fill().await;
        }
        self.buf.drain(..n).collect()
    }

    async fn read_reply(&mut self) -> Reply {
        let status_line = self.line().await;
        let status = status_line
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("status line {status_line:?}"));
        let mut headers = Vec::new();
        loop {
            let line = self.line().await;
            if line.is_empty() {
                break;
            }
            let (k, v) = line.split_once(':').unwrap();
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
        let mut reply = Reply {
            status,
            headers,
            body: Vec::new(),
        };
        if let Some(len) = reply.header("content-length") {
            let len = len.parse().unwrap();
            reply.body = self.take(len).await;
        } else if reply
            .header("transfer-encoding")
            .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
        {
            loop {
                let size = self.line().await;
                let size =
                    usize::from_str_radix(size.split(';').next().unwrap().trim(), 16).unwrap();
                if size == 0 {
                    self.line().await;
                    break;
                }
                let chunk = self.take(size).await;
                reply.body.extend_from_slice(&chunk);
                self.take(2).await;
            }
        }
        reply
    }
}

fn request(method: &str, port: u16, path: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in extra {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.into_bytes()
}

fn get(port: u16, path: &str) -> Vec<u8> {
    request("GET", port, path, &[])
}

async fn exchange(port: u16, req: &[u8]) -> Reply {
    Conn::open(port).await.send(req).await
}

// ---------------------------------------------------------------- AC-09.c

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_preflight_ignores_the_knobs_and_options_without_request_method_is_405() {
    let fx = fx().await;
    let info = fx.start(def(knobs(2000, 100.0), None)).await;
    let port = info.port;
    let started = Instant::now();
    let pre = exchange(
        port,
        &request(
            "OPTIONS",
            port,
            "/v1/users",
            &[("Access-Control-Request-Method", "POST")],
        ),
    )
    .await;
    // "preflight với knobs `latency_ms 2000`, `error_rate 100` → 204 trong < 1 s"
    assert_eq!(pre.status, 204);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "preflight took {:?}",
        started.elapsed()
    );
    // "`OPTIONS /v1/users` không `Access-Control-Request-Method` → 405 `Allow: GET, POST`"
    let bare = exchange(port, &request("OPTIONS", port, "/v1/users", &[])).await;
    assert_eq!(bare.status, 405);
    assert_eq!(bare.header("allow"), Some("GET, POST"));
}

// ---------------------------------------------------------------- AC-13

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_latency_delays_the_answer_and_the_hit() {
    let fx = fx().await;
    let info = fx.start(def(knobs(300, 0.0), None)).await;
    let started = Instant::now();
    let reply = exchange(info.port, &get(info.port, "/v1/users")).await;
    // "knobs `latency_ms 300` → một `GET` mất ≥ 300 ms"
    assert_eq!(reply.status, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "GET took {:?}",
        started.elapsed()
    );
    // "hit tương ứng `ms ≥ 300` (`eventually`)"
    let hits = traffic_of(&fx.engine, info.id, 1).await;
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].ms >= 300, "hit ms {}", hits[0].ms);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_error_rate_100_injects_500() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 100.0), None)).await;
    let mut conn = Conn::open(info.port).await;
    for _ in 0..5 {
        let reply = conn.send(&get(info.port, "/v1/users")).await;
        // "`error_rate 100` → 5 `GET /v1/users` đều 500 body `code "mock.injected_error"`"
        assert_eq!(reply.status, 500);
        assert_eq!(reply.code().as_deref(), Some("mock.injected_error"));
    }
}

async fn statuses(fx: &Fx, seed: Option<u64>) -> Vec<u16> {
    let info = fx.start(def(knobs(0, 50.0), seed)).await;
    let mut conn = Conn::open(info.port).await;
    let mut out = Vec::new();
    for _ in 0..20 {
        out.push(conn.send(&get(info.port, "/v1/users")).await.status);
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_the_same_seed_gives_the_same_status_sequence() {
    let fx = fx().await;
    // "`error_rate 50`, `seed Some(7)`: dãy status 20 `GET` tuần tự của mock A = của mock
    // B mới cùng seed; dãy có cả 200 và 500"
    let a = statuses(&fx, Some(7)).await;
    let b = statuses(&fx, Some(7)).await;
    assert_eq!(a, b);
    assert!(a.contains(&200) && a.contains(&500), "{a:?}");
    assert!(a.iter().all(|s| *s == 200 || *s == 500), "{a:?}");
    // "`seed None` vẫn chạy"
    let none = statuses(&fx, None).await;
    assert!(none.iter().all(|s| *s == 200 || *s == 500), "{none:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_stop_does_not_wait_for_a_sleeping_request() {
    let fx = fx().await;
    let info = fx.start(def(knobs(30_000, 0.0), None)).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    conn.stream
        .write_all(&get(port, "/v1/users"))
        .await
        .unwrap();
    let pending = tokio::spawn(async move {
        let mut chunk = [0u8; 1024];
        let _ = conn.stream.read(&mut chunk).await;
    });
    // The request reaches the server and starts its 30 s latency.
    sleep(Duration::from_millis(300)).await;
    // "request đang ngủ `latency_ms 30000` → `mock_stop` trả ≤ 1 s"
    let started = Instant::now();
    let stopped = timeout(
        Duration::from_secs(1),
        Box::pin(fx.engine.mock_stop(info.id)),
    )
    .await
    .expect("mock_stop within 1 s")
    .unwrap();
    assert!(stopped);
    // "request đó kết thúc (lỗi kết nối hoặc trả lời) ≤ 2 s"
    timeout(
        Duration::from_secs(2).saturating_sub(started.elapsed()),
        pending,
    )
    .await
    .expect("the sleeping request ends within 2 s")
    .unwrap();
}

// ---------------------------------------------------------------- AC-14

#[tokio::test(flavor = "multi_thread")]
async fn ac14_abc_update_applies_without_restart_and_sends_changed() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    assert_eq!(conn.send(&get(port, "/v1/users")).await.status, 200);
    let mut rx = fx.engine.subscribe_mocks();

    let updated = fx.update(info.id, knobs(0, 100.0)).await.unwrap();
    // AC-14.a: "`mock_update(id, {0, 100})` → `MockInfo.knobs` mới, `port`/`url` không đổi"
    assert_eq!(updated.knobs, knobs(0, 100.0));
    assert_eq!(updated.port, info.port);
    assert_eq!(updated.url, info.url);
    assert!(updated.running);
    // AC-14.b: "một kết nối keep-alive ... mở trước `mock_update` vẫn gửi được request sau
    // đó (không restart socket)"; AC-14.a: "request kế tiếp 500"
    let after = conn.send(&get(port, "/v1/users")).await;
    assert_eq!(after.status, 500);
    assert_eq!(after.code().as_deref(), Some("mock.injected_error"));
    let fresh = exchange(port, &get(port, "/v1/users")).await;
    assert_eq!(fresh.status, 500);
    // AC-14.c: "`subscribe_mocks` nhận `Changed` có `knobs.error_rate 100`"
    let changed = next_changed(&mut rx, info.id).await;
    assert_eq!(changed.knobs.error_rate, 100.0);
    assert!(changed.running);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_invalid_knobs_keep_the_old_ones_and_an_unknown_id_is_not_found() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    // "`mock_update(id, {60001, 0})` → `mock.invalid_knobs`, `mock_list` vẫn knobs cũ"
    let err = fx.update(info.id, knobs(60_001, 0.0)).await.unwrap_err();
    assert_eq!(err.code(), "mock.invalid_knobs");
    assert!(
        matches!(
            err,
            EngineError::MockInvalidKnobs {
                field: "latency_ms"
            }
        ),
        "{err:?}"
    );
    let list = fx.engine.mock_list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].knobs, knobs(0, 0.0));
    // "id lạ (không chạy, không lưu) → `mock.not_found {id}`"
    let unknown = Id::new();
    let err = fx.update(unknown, knobs(0, 0.0)).await.unwrap_err();
    assert_eq!(err.code(), "mock.not_found");
    assert!(
        matches!(err, EngineError::MockNotFound { id } if id == unknown),
        "{err:?}"
    );
}

// ---------------------------------------------------------------- AC-15

#[tokio::test(flavor = "multi_thread")]
async fn ac15_ab_each_request_is_one_hit_in_seq_order() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    let port = info.port;
    let mut rx = fx.engine.subscribe_mocks();
    let before = now_ms();
    let mut conn = Conn::open(port).await;
    assert_eq!(conn.send(&get(port, "/v1/users?page=2")).await.status, 200);
    assert_eq!(conn.send(&get(port, "/v1/users/me")).await.status, 200);
    assert_eq!(conn.send(&get(port, "/v1/nope")).await.status, 404);
    let hits = traffic_of(&fx.engine, info.id, 3).await;
    let after = now_ms();
    // AC-15.a: "hit có đủ field; `seq` 1, 2, 3 cho ba request; `method`, `path` (gồm
    // query), `status`, `source`, `operation` đúng của request"
    assert_eq!(hits.len(), 3, "{hits:?}");
    let want = [
        (
            1,
            "/v1/users?page=2",
            200,
            MockHitSource::SpecExample,
            Some("GET /users"),
        ),
        (
            2,
            "/v1/users/me",
            200,
            MockHitSource::SpecExample,
            Some("GET /users/me"),
        ),
        (3, "/v1/nope", 404, MockHitSource::NoRoute, None),
    ];
    for (hit, (seq, path, status, source, operation)) in hits.iter().zip(want) {
        assert_eq!(hit.mock, info.id);
        assert_eq!(hit.seq, seq);
        assert_eq!(hit.method, "GET");
        assert_eq!(hit.path, path);
        assert_eq!(hit.status, status);
        assert_eq!(hit.source, source);
        assert_eq!(hit.operation.as_deref(), operation);
        // "`at_ms` = Unix ms"
        assert!(
            (before..=after).contains(&hit.at_ms),
            "at_ms {} outside {before}..={after}",
            hit.at_ms
        );
    }
    // AC-15.b: "`MockEvent::Traffic` nhận theo thứ tự `seq`"
    let mut seen = Vec::new();
    timeout(EVENT, async {
        while seen.len() < 3 {
            if let MockEvent::Traffic { hit } = rx.recv().await.unwrap() {
                seen.push(hit);
            }
        }
    })
    .await
    .expect("three Traffic events in time");
    assert_eq!(seen.iter().map(|h| h.seq).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(seen, hits);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_the_log_keeps_the_last_200_hits() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    let mut conn = Conn::open(info.port).await;
    for _ in 0..250 {
        conn.send(&get(info.port, "/v1/users")).await;
    }
    // "250 request → `mock_traffic(id)` dài 200, `seq` đầu 51, cuối 250, tăng dần"
    let end = Instant::now() + EVENT;
    let hits = loop {
        let hits = fx.engine.mock_traffic(info.id).unwrap();
        if hits.last().is_some_and(|h| h.seq == 250) || Instant::now() >= end {
            break hits;
        }
        sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(hits.len(), 200);
    let seqs: Vec<u64> = hits.iter().map(|h| h.seq).collect();
    assert_eq!(seqs, (51..=250).collect::<Vec<u64>>());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_sensitive_query_values_are_masked_and_no_header_or_body_is_kept() {
    let fx = fx().await;
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    let port = info.port;
    let mut conn = Conn::open(port).await;
    conn.send(&get(port, "/v1/users?page=1&token=abc")).await;
    conn.send(&get(port, "/v1/users?Access_Token=x")).await;
    let hits = traffic_of(&fx.engine, info.id, 2).await;
    // "`/v1/users?page=1&token=abc` và `?Access_Token=x` → path `…token=***`,
    // `…Access_Token=***`"
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert_eq!(hits[0].path, "/v1/users?page=1&token=***");
    assert_eq!(hits[1].path, "/v1/users?Access_Token=***");
    // "hit không có field header/body": exactly the `MockHit` fields of › Model.
    for hit in &hits {
        let value = serde_json::to_value(hit).unwrap();
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "at_ms",
                "method",
                "mock",
                "ms",
                "operation",
                "path",
                "seq",
                "source",
                "status"
            ]
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_e_changed_on_start_and_stop_and_unknown_traffic_is_not_found() {
    let fx = fx().await;
    let mut rx = fx.engine.subscribe_mocks();
    let info = fx.start(def(knobs(0, 0.0), None)).await;
    // "`Changed` khi start (`running true`) và stop (`running false`)"
    let started = next_changed(&mut rx, info.id).await;
    assert!(started.running);
    assert!(Box::pin(fx.engine.mock_stop(info.id)).await.unwrap());
    let stopped = next_changed(&mut rx, info.id).await;
    assert!(!stopped.running);
    // "`mock_traffic` id lạ → `mock.not_found`"
    let unknown = Id::new();
    let err = fx.engine.mock_traffic(unknown).unwrap_err();
    assert_eq!(err.code(), "mock.not_found");
    assert!(
        matches!(err, EngineError::MockNotFound { id } if id == unknown),
        "{err:?}"
    );
}

// ---------------------------------------------------------------- stop ordering

/// Races of each ordering test; one is enough to fail without the fix in most runs.
const RACE_ROUNDS: u32 = 30;

/// The `Changed` events of `id` left in `rx`, oldest first; a lag drops the oldest.
fn changed_of(rx: &mut broadcast::Receiver<MockEvent>, id: Id) -> Vec<MockEvent> {
    let mut out = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(event) => match &event {
                MockEvent::Changed { info } if info.id == id => out.push(event),
                MockEvent::Traffic { hit } if hit.mock == id => out.push(event),
                _ => {}
            },
            Err(TryRecvError::Lagged(_)) => {}
            Err(_) => return out,
        }
    }
}

// A knob update racing a stop (debounce firing as the switch goes off)
// never reports the stopped mock running after the stop's `Changed`.
#[test]
fn an_update_racing_a_stop_never_shows_the_stopped_mock_running() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let fx = rt.block_on(fx());
    let engine = &fx.engine;
    let id = rt.block_on(engine.mock_server_create(USERS)).unwrap().id;
    // Any free port, so parallel tests never share one.
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.mock_servers.iter_mut().for_each(|m| m.port = 0);
    engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    for round in 0..RACE_ROUNDS {
        rt.block_on(Box::pin(engine.mock_start_saved(id))).unwrap();
        let (mut events, mut updated) = (engine.subscribe_mocks(), engine.subscribe_mocks());
        std::thread::scope(|s| {
            s.spawn(|| {
                // Updates until one sees the mock stopped; most of each is the save.
                while rt
                    .block_on(Box::pin(engine.mock_update(id, knobs(round, 0.0))))
                    .unwrap()
                    .running
                {}
            });
            rt.block_on(async {
                next_changed(&mut updated, id).await;
                assert!(Box::pin(engine.mock_stop(id)).await.unwrap());
            });
        });
        let states: Vec<bool> = changed_of(&mut events, id)
            .into_iter()
            .filter_map(|e| match e {
                MockEvent::Changed { info } => Some(info.running),
                MockEvent::Traffic { .. } => None,
            })
            .collect();
        let first_stopped = states.iter().position(|running| !running);
        let first_stopped = first_stopped.unwrap_or_else(|| panic!("round {round}: {states:?}"));
        assert!(
            states[first_stopped..].iter().all(|running| !running),
            "round {round}: running after the stop: {states:?}"
        );
        assert!(engine.mock_list().is_empty());
    }
}

/// Keep-alive `GET /v1/users` on `port` until the connection ends; the replies read.
async fn hammer(port: u16) -> u64 {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)).await else {
        return 0;
    };
    let (mut answered, mut buf) = (0, Vec::new());
    loop {
        if stream.write_all(&get(port, "/v1/users")).await.is_err() {
            return answered;
        }
        // One reply: the head, then `content-length` bytes of body.
        let reply = loop {
            let head = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
            if let Some(head) = head {
                let text = String::from_utf8_lossy(&buf[..head]).to_ascii_lowercase();
                let len: usize = (text.lines())
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .map_or(0, |v| v.trim().parse().unwrap());
                if buf.len() >= head + len {
                    break head + len;
                }
            }
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
                _ => return answered,
            }
        };
        buf.drain(..reply);
        answered += 1;
    }
}

// No `Traffic` follows the stop's `Changed`, and every answer a client
// got had its hit sent before it (the CLI prints each served hit before `stopped`).
#[tokio::test(flavor = "multi_thread")]
async fn no_hit_follows_the_stop_and_every_answer_had_its_hit() {
    let fx = fx().await;
    for round in 0..RACE_ROUNDS * 10 {
        let info = fx.start(def(knobs(0, 0.0), None)).await;
        let (mut events, mut first) = (fx.engine.subscribe_mocks(), fx.engine.subscribe_mocks());
        let clients: Vec<_> = (0..8).map(|_| tokio::spawn(hammer(info.port))).collect();
        timeout(EVENT, async {
            while !matches!(first.recv().await.unwrap(), MockEvent::Traffic { .. }) {}
        })
        .await
        .expect("a hit in time");
        assert!(Box::pin(fx.engine.mock_stop(info.id)).await.unwrap());
        let mut answered = 0;
        for client in clients {
            answered += timeout(EXCHANGE, client).await.unwrap().unwrap();
        }
        let events = changed_of(&mut events, info.id);
        let stop = events
            .iter()
            .position(|e| matches!(e, MockEvent::Changed { info } if !info.running))
            .unwrap_or_else(|| panic!("round {round}: no stop"));
        assert_eq!(
            stop,
            events.len() - 1,
            "round {round}: event after the stop"
        );
        // `seq` counts from 1 without gaps, so the last one is the number of hits sent.
        let hits = events[..stop]
            .iter()
            .filter_map(|e| match e {
                MockEvent::Traffic { hit } => Some(hit.seq),
                MockEvent::Changed { .. } => None,
            })
            .max()
            .unwrap_or(0);
        assert!(
            answered <= hits,
            "round {round}: {answered} answers, {hits} hits"
        );
    }
}
