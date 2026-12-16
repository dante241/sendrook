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
use std::task::Poll;
use std::time::Duration;

use sendrook_model::{Id, MockDef, MockEvent, MockInfo, MockKnobs};
use sendrook_spec::fixture::{MOCK_USERS, MOCK_USERS_BROKEN, MOCK_USERS_V2};
use tokio::sync::broadcast;
use tokio::time::{Instant, sleep, timeout};

use crate::support::mock::{
    BUDGET, Fx, Reply, USERS, eventually, get, get_h, refused, save_example, scenario_e, spec,
    users,
};

// ---------------------------------------------------------------- fixture

fn def() -> MockDef {
    crate::support::mock::def(spec(USERS), MockKnobs::default())
}

/// A `MOCK_USERS` mock with the watcher settled.
async fn running() -> (Fx, MockInfo) {
    let fx = users().await;
    sleep(Duration::from_millis(500)).await;
    let info = fx.start(def()).await;
    (fx, info)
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

/// `GET /v1/pets` once it answers 200 within `BUDGET`.
async fn pets_served(port: u16) -> Option<Reply> {
    eventually(BUDGET, || async move {
        let r = get(port, "/v1/pets").await;
        (r.status == 200).then_some(r)
    })
    .await
}

// ---------------------------------------------------------------- AC-16

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_outside_write_reloads_the_table() {
    let (fx, info) = running().await;
    let mut rx = fx.mocks.subscribe_mocks();
    fx.put(USERS, MOCK_USERS_V2.as_bytes());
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
    let mut rx = fx.mocks.subscribe_mocks();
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
    let mut rx = fx.mocks.subscribe_mocks();
    fx.put(USERS, MOCK_USERS_BROKEN.as_bytes());
    // "`Changed.error.code == "spec.syntax"`"
    let broken = changed_where(&mut rx, info.id, |i| i.error.is_some()).await;
    assert_eq!(broken.error.unwrap().code, "spec.syntax");
    // "ghi `MOCK_USERS_BROKEN` → `GET /v1/users` vẫn 200"
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    // "ghi lại `MOCK_USERS` → `Changed.error == None`"
    fx.put(USERS, MOCK_USERS.as_bytes());
    let fixed = changed_where(&mut rx, info.id, |i| i.error.is_none()).await;
    assert_eq!(fixed.operations, info.operations);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_deleted_spec_keeps_the_old_table() {
    let (fx, info) = running().await;
    let mut rx = fx.mocks.subscribe_mocks();
    std::fs::remove_file(fx.root.join(USERS)).unwrap();
    // "`Changed.error.code == "spec.not_found"`"
    let gone = changed_where(&mut rx, info.id, |i| i.error.is_some()).await;
    assert_eq!(gone.error.unwrap().code, "spec.not_found");
    // "xoá `specs/users.yaml` → bảng cũ vẫn đáp"
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_example_delete_and_save_update_the_examples() {
    let e = scenario_e().await;
    let fx = &e.fx;
    let info = fx.start(def()).await;
    assert_eq!(info.examples, 3, "{:?}", info.warnings);
    let port = info.port;
    let probe = [("X-Probe", "on")];
    assert_eq!(get_h(port, "/v1/health", &probe).await.status, 200);
    let mut rx = fx.mocks.subscribe_mocks();
    // "`example_delete` example `up` (ghi của chính engine, không `WorkspaceEvent`) →
    // `Changed.examples` 3 → 2, `GET /v1/health` + header → 404"
    fx.engine.example_delete(e.up).await.unwrap();
    changed_where(&mut rx, info.id, |i| i.examples == 2).await;
    assert_eq!(get_h(port, "/v1/health", &probe).await.status, 404);
    // "rồi `example_save` lại `up` → `Changed.examples` 2 → 3, `GET /v1/health` +
    // header → 200"
    save_example(fx, e.health, "up").await;
    changed_where(&mut rx, info.id, |i| i.examples == 3).await;
    assert_eq!(get_h(port, "/v1/health", &probe).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_burst_of_renames_serves_the_last_content() {
    let (fx, info) = running().await;
    let staging = fx.root.parent().unwrap().join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    // "5 nội dung (cuối là `MOCK_USERS_V2`) chuẩn bị ngoài workspace"
    let prepared: Vec<PathBuf> = (0..5)
        .map(|i| {
            let text = if i == 4 {
                MOCK_USERS_V2.to_string()
            } else {
                format!("{MOCK_USERS}# write {i}\n")
            };
            let p = staging.join(format!("v{i}.yaml"));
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
    fx.put(USERS, MOCK_USERS_V2.as_bytes());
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
    let fx = users().await;
    let (a, b) = (fx.start(def()).await, fx.start(def()).await);
    // "hai mock chạy; `mock_stop_all()` → `mock_list() == []`"
    fx.mocks.mock_stop_all(&fx.engine);
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    // "cả hai cổng bị từ chối ≤ 2 s"
    assert!(refused(a.port).await, "port a open");
    assert!(refused(b.port).await, "port b open");
}

// The last API Design window closes (`mock_stop_all`) while a start is
// still building its table: that mock does not run unseen.
#[tokio::test(flavor = "multi_thread")]
async fn stop_all_during_a_start_leaves_no_mock_running() {
    let fx = users().await;
    let mut start = Box::pin(fx.mocks.mock_start(&fx.engine, def()));
    // One poll: the start is now waiting for its table.
    let first = std::future::poll_fn(|cx| Poll::Ready(start.as_mut().poll(cx))).await;
    assert!(first.is_pending(), "{first:?}");
    fx.mocks.mock_stop_all(&fx.engine);
    let info = start.await.unwrap();
    assert!(!info.running, "{info:?}");
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    assert!(refused(info.port).await, "port open");
}
