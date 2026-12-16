//! Saved load tests and monitors in `settings.json` through `Engine` (AC-05.a, c, d, e, g);
//! the IPC events and scheduler reload (AC-05.b, f) are in `sendrook-app` `m6b::`.

use sendrook_load::LoadEngine as _;
use sendrook_model::{Id, Schedule};
use sendrook_monitor::MonitorEngine;

use super::support::*;

fn settings_json(ops: &Ops) -> serde_json::Value {
    serde_json::from_slice(&ops.settings_bytes()).expect("settings.json")
}

#[tokio::test]
async fn ac05_a_saved_load_test_belongs_to_its_workspace() {
    let ops = ops_fx().await;
    let mut spike = ops.spike();
    let foreign = Id::new();
    spike.workspace_id = foreign;
    spike.root = "/elsewhere".into();
    let saved = ops.engine.save_load_test(spike.clone()).await.unwrap();
    assert_eq!(saved.workspace_id, ops.ws_id);
    assert_eq!(saved.root, ops.root_str());
    assert_eq!(ops.engine.load_tests(), vec![saved.clone()]);
    assert_eq!(saved.name, "Checkout spike");
    let (_dir, other) = ops.other_workspace().await;
    assert!(other.load_tests().is_empty());
}

#[tokio::test]
async fn ac05_c_save_and_mute_monitor() {
    let ops = ops_fx().await;
    let health = ops.health();
    let saved = ops.engine.save_monitor(health.clone()).await.unwrap();
    assert_eq!(ops.engine.monitors(), vec![saved.clone()]);
    assert_eq!(saved.id, health.id);
    let until = t(23, 0) + 3_600_000;
    ops.engine.mute_monitor(health.id, until).await.unwrap();
    assert_eq!(ops.engine.monitors()[0].mute_until_ms, Some(until));
    let file = settings_json(&ops);
    assert_eq!(file["monitors"][0]["mute_until_ms"], until);
}

#[tokio::test]
async fn ac05_d_invalid_saves_are_refused_and_file_unchanged() {
    let ops = ops_fx().await;
    ops.engine.save_monitor(ops.nightly()).await.unwrap();
    let before = ops.settings_bytes();
    for name in ["", "  "] {
        let mut m = ops.health();
        m.name = name.into();
        assert_err(
            &ops.engine.save_monitor(m).await,
            "saved.name_required",
            &[],
        );
        let mut t = ops.spike();
        t.name = name.into();
        assert_err(
            &ops.engine.save_load_test(t).await,
            "saved.name_required",
            &[],
        );
    }
    let mut m = ops.health();
    m.schedule = Schedule::Interval { minutes: 0 };
    assert_err(
        &ops.engine.save_monitor(m).await,
        "monitor.schedule_invalid",
        &[("value", "0")],
    );
    let mut t = ops.spike();
    t.spec.vus = "0".into();
    assert_err(
        &ops.engine.save_load_test(t).await,
        "load.invalid",
        &[("field", "vus")],
    );
    assert_eq!(ops.settings_bytes(), before);
}

#[tokio::test]
async fn ac05_e_unknown_id_is_saved_not_found() {
    let ops = ops_fx().await;
    let id = Id::new();
    let want = [("id", id.to_string())];
    let want: Vec<(&str, &str)> = want.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_err(
        &ops.engine.delete_monitor(id).await,
        "saved.not_found",
        &want,
    );
    assert_err(
        &ops.engine.delete_load_test(id).await,
        "saved.not_found",
        &want,
    );
    assert_err(
        &ops.engine.mute_monitor(id, t(23, 0)).await,
        "saved.not_found",
        &want,
    );
}

#[tokio::test]
async fn ac05_g_save_again_replaces_and_delete_empties() {
    let ops = ops_fx().await;
    let spike = ops.spike();
    ops.engine.save_load_test(spike.clone()).await.unwrap();
    assert_eq!(
        settings_json(&ops)["load_tests"][0]["name"],
        "Checkout spike"
    );
    let mut renamed = spike.clone();
    renamed.name = "Checkout soak".into();
    ops.engine.save_load_test(renamed).await.unwrap();
    let list = ops.engine.load_tests();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Checkout soak");
    let file = settings_json(&ops);
    assert_eq!(file["load_tests"].as_array().unwrap().len(), 1);
    assert_eq!(file["load_tests"][0]["name"], "Checkout soak");
    ops.engine.delete_load_test(spike.id).await.unwrap();
    assert!(ops.engine.load_tests().is_empty());
    assert!(settings_json(&ops).get("load_tests").is_none());
}
