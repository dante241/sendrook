//! AC-16, AC-17: a running mock reloads when its spec or linked collection changes
//! (outside writes, the app's own saves, broken and deleted specs, example writes, a
//! burst of renames) and releases its port when the engine goes away or on
//! `mock_stop_all`.

use std::fs;
use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_model::{MockInfo, MockKnobs, ResponseRef};
use tokio::time::sleep;

use super::support::*;

/// A `MOCK_USERS` mock with the watcher settled.
async fn running() -> (Fx, MockInfo) {
    let fx = users().await;
    sleep(Duration::from_millis(500)).await;
    let info = fx.start_users(MockKnobs::default()).await;
    (fx, info)
}

/// Whether `GET /v1/pets` answers 200 within `BUDGET`.
async fn pets_served(port: u16) -> Option<Reply> {
    eventually(BUDGET, || async move {
        let r = get(port, "/v1/pets").await;
        (r.status == 200).then_some(r)
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_outside_write_reloads_the_table() {
    let (fx, info) = running().await;
    let mut rx = fx.mocks.subscribe_mocks();
    fx.put(USERS, MOCK_USERS_V2.as_bytes());
    let r = pets_served(info.port)
        .await
        .expect("pets not served within 2 s");
    assert_eq!(r.body, br#"[{"id":1,"name":"Rex"}]"#);
    changed_where(&mut rx, info.id, |i| i.operations == 6 && i.error.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_spec_save_of_the_app_reloads_too() {
    let (fx, info) = running().await;
    fx.engine
        .spec_save(USERS, MOCK_USERS_V2, None)
        .await
        .unwrap();
    assert!(
        pets_served(info.port).await.is_some(),
        "pets not served within 2 s"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_broken_spec_keeps_the_old_table_then_recovers() {
    let (fx, info) = running().await;
    let mut rx = fx.mocks.subscribe_mocks();
    fx.put(USERS, MOCK_USERS_BROKEN.as_bytes());
    changed_where(&mut rx, info.id, |i| {
        i.error.as_ref().is_some_and(|e| e.code == "spec.syntax")
    })
    .await;
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    fx.put(USERS, MOCK_USERS.as_bytes());
    changed_where(&mut rx, info.id, |i| i.error.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_deleted_spec_keeps_the_old_table() {
    let (fx, info) = running().await;
    let mut rx = fx.mocks.subscribe_mocks();
    fs::remove_file(fx.path(USERS)).unwrap();
    changed_where(&mut rx, info.id, |i| {
        i.error.as_ref().is_some_and(|e| e.code == "spec.not_found")
    })
    .await;
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_example_delete_and_save_update_the_examples() {
    let e = scenario_e().await;
    let fx = &e.fx;
    let info = fx.start_users(MockKnobs::default()).await;
    assert_eq!(info.examples, 3);
    let mut rx = fx.mocks.subscribe_mocks();
    let port = info.port;
    fx.engine.example_delete(e.up).await.unwrap();
    changed_where(&mut rx, info.id, |i| i.examples == 2).await;
    let gone = eventually(BUDGET, || async move {
        let r = get_h(port, "/v1/health", &[("X-Probe", "on")]).await;
        (r.status == 404).then_some(())
    })
    .await;
    assert!(gone.is_some(), "health example still served");
    // The same response again, sent to the fixture server, saved as `up`.
    let tab = sendrook_model::Id::new().to_string();
    let view = fx
        .engine
        .send_for_tab(&tab, e.health, Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .unwrap();
    fx.engine
        .example_save(
            e.health,
            ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            "up".into(),
            false,
        )
        .await
        .unwrap();
    changed_where(&mut rx, info.id, |i| i.examples == 3).await;
    let back = eventually(BUDGET, || async move {
        let r = get_h(port, "/v1/health", &[("X-Probe", "on")]).await;
        (r.status == 200).then_some(())
    })
    .await;
    assert!(back.is_some(), "health example not served again");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_burst_of_renames_serves_the_last_content() {
    let (fx, info) = running().await;
    let staging = fx.tmp.path().join("staging");
    fs::create_dir_all(&staging).unwrap();
    let mut prepared = vec![];
    for i in 0..5 {
        let text = if i == 4 {
            MOCK_USERS_V2.to_string()
        } else {
            format!("{MOCK_USERS}# write {i}\n")
        };
        let p = staging.join(format!("v{i}.yaml"));
        fs::write(&p, text).unwrap();
        prepared.push(p);
    }
    for p in &prepared {
        fs::rename(p, fx.path(USERS)).unwrap();
    }
    assert!(
        pets_served(info.port).await.is_some(),
        "last write not served"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_dropping_the_engine_releases_the_port() {
    let (fx, info) = running().await;
    fx.put(USERS, MOCK_USERS_V2.as_bytes());
    assert!(pets_served(info.port).await.is_some(), "no reload");
    drop(fx);
    assert!(
        refused(info.port).await,
        "port open after the engine was dropped"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_stop_all_stops_every_mock() {
    let fx = users().await;
    let a = fx.start_users(MockKnobs::default()).await;
    let b = fx.start_users(MockKnobs::default()).await;
    fx.mocks.mock_stop_all(&fx.engine);
    assert_eq!(fx.mocks.mock_list(&fx.engine), vec![]);
    assert!(refused(a.port).await, "port a open");
    assert!(refused(b.port).await, "port b open");
}
