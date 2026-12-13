//! Monitor and run history commands over IPC (AC-05.b, AC-16.a–c, e) and the regenerated
//! bindings (AC-01.d). Scheduler runs (`fire_due`) are in `scheduler.rs`.

use std::fs;

use sendrook_model::Id;
use serde_json::{Value, json};

use super::support::*;

const NEW_TYPES: [&str; 18] = [
    "Monitor",
    "SavedLoadTest",
    "LoadSpec",
    "MonitorStatus",
    "RunRecordSummary",
    "RunRecord",
    "RunQuery",
    "LoadTestOpen",
    "MonitorFailed",
    "MonitorRan",
    "LoadProgress",
    "ReportFile",
    "LoadReport",
    "LoadEvent",
    "ChartAxis",
    "LoadPlan",
    "Schedule",
    "LoadTestSection",
];

const NEW_COMMANDS: [&str; 18] = [
    "loadCheck",
    "loadStart",
    "loadCancel",
    "loadReportName",
    "loadExport",
    "loadReportList",
    "loadReportOpen",
    "loadTestList",
    "loadTestSave",
    "loadTestDelete",
    "monitorList",
    "monitorSave",
    "monitorDelete",
    "monitorMute",
    "monitorShowRun",
    "runHistoryList",
    "runHistoryGet",
    "windowOpenLoadTest",
];

fn status_of<'a>(list: &'a Value, id: &Value) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|s| s["monitor"]["id"] == *id)
        .unwrap_or_else(|| panic!("monitor {id} not listed: {list}"))
}

fn settings_file(fx: &OpsFx) -> Value {
    serde_json::from_str(&fs::read_to_string(fx.data.path().join("settings.json")).unwrap())
        .unwrap()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[test]
fn ac01_d_bindings_have_the_new_types_and_commands() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for name in NEW_TYPES {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
    for cmd in NEW_COMMANDS {
        assert!(
            bindings.contains(&format!("{cmd}: (")),
            "bindings.ts lacks {cmd}"
        );
    }
    let pin = read("tests/bindings.rs");
    assert!(
        pin.contains("LoadReport"),
        "tests/bindings.rs does not pin LoadReport"
    );
}

#[test]
fn ac05_b_monitor_commands_notify_every_window_once_and_reload() {
    let fx = ops_fx();
    let lt = fx.loadtest(Some(fx.ws.me));
    let (on_main, on_lt) = (
        on_window(&fx.main, "settings://changed"),
        on_window(&lt, "settings://changed"),
    );
    let health = fx.save_monitor(&fx.health());
    for sink in [&on_main, &on_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].to_string().contains("Health check"), "{}", got[0]);
    }
    let list = ok(&fx.lt(), "monitor_list", json!({}));
    assert!(
        status_of(&list, &health["id"])["next_unix_ms"].is_u64(),
        "{list}"
    );
    ok(&fx.main, "monitor_mute", json!({ "id": health["id"] }));
    assert_eq!(settled(&on_main).len(), 2);
    assert_eq!(settled(&on_lt).len(), 2);

    let snapshot = ok(&fx.main, "settings_get", json!({}));
    let mut settings = snapshot["settings"].clone();
    settings["monitors"][0]["enabled"] = json!(false);
    ok(
        &fx.main,
        "settings_set",
        json!({ "settings": settings, "expectedRevision": snapshot["revision"] }),
    );
    let list = ok(&fx.lt(), "monitor_list", json!({}));
    assert!(
        status_of(&list, &health["id"])["next_unix_ms"].is_null(),
        "{list}"
    );

    ok(&fx.lt(), "monitor_delete", json!({ "id": health["id"] }));
    let got = settled(&on_lt);
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(!got[3].to_string().contains("Health check"), "{}", got[3]);
}

#[test]
fn ac16_a_monitor_list_is_of_the_callers_workspace() {
    let fx = ops_fx();
    let health = fx.save_monitor(&fx.health());
    let nightly = fx.save_monitor(&fx.nightly());
    let other = ops_dir(&fx.server.base);
    let mut foreign = fx.health();
    foreign["workspace_id"] = json!(other.ws_id);
    foreign["root"] = json!(other.root_str());
    let opened = ok(
        &fx.main,
        "window_open",
        json!({ "target": { "type": "workspace", "path": other.root() } }),
    );
    let w2 = window_of(&fx.app, opened["label"].as_str().unwrap());
    let w2 = window_of(&fx.app, &open_loadtest(&w2, None, "load"));
    let foreign = ok(&w2, "monitor_save", json!({ "monitor": foreign }));

    let list = ok(&fx.lt(), "monitor_list", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");
    let h = status_of(&list, &health["id"]);
    assert_eq!(h["target_label"], "Auth › Me");
    assert!(h["last"].is_null());
    assert!(h["next_unix_ms"].is_u64());
    assert!(status_of(&list, &nightly["id"])["next_unix_ms"].is_null());
    let theirs = ok(&w2, "monitor_list", json!({}));
    assert_eq!(theirs.as_array().unwrap().len(), 1, "{theirs}");
    assert_eq!(theirs[0]["monitor"]["id"], foreign["id"]);
}

#[test]
fn ac16_b_save_and_delete_write_settings_and_schedule() {
    let fx = ops_fx();
    let before = now_ms();
    let health = fx.save_monitor(&fx.health());
    assert_eq!(settings_file(&fx)["monitors"][0]["id"], health["id"]);
    let list = ok(&fx.lt(), "monitor_list", json!({}));
    let next = status_of(&list, &health["id"])["next_unix_ms"]
        .as_u64()
        .unwrap();
    assert!(
        next >= before + 15 * 60_000 && next <= now_ms() + 15 * 60_000,
        "{next}"
    );
    ok(&fx.lt(), "monitor_delete", json!({ "id": health["id"] }));
    assert!(settings_file(&fx).get("monitors").is_none());
    assert_eq!(ok(&fx.lt(), "monitor_list", json!({})), json!([]));
}

#[test]
fn ac16_c_mute_is_one_hour_from_now() {
    let fx = ops_fx();
    let health = fx.save_monitor(&fx.health());
    let now = now_ms();
    ok(&fx.main, "monitor_mute", json!({ "id": health["id"] }));
    let list = ok(&fx.lt(), "monitor_list", json!({}));
    let until = status_of(&list, &health["id"])["monitor"]["mute_until_ms"]
        .as_u64()
        .unwrap();
    assert!(
        (now + 3_600_000 - 5_000..=now + 3_600_000 + 5_000).contains(&until),
        "{until} vs {now}"
    );
}

#[test]
fn ac16_e_unknown_ids_are_coded() {
    let fx = ops_fx();
    let query = json!({ "query": { "monitor_id": null, "kind": null, "limit": 0 } });
    assert_eq!(ok(&fx.lt(), "run_history_list", query), json!([]));
    let id = Id::new();
    let e = err(&fx.lt(), "run_history_get", json!({ "id": id }));
    assert_eq!(code(&e), "run_history.not_found");
    assert_eq!(e["detail"]["id"], json!(id));
    let e = err(&fx.main, "monitor_mute", json!({ "id": id }));
    assert_eq!(code(&e), "saved.not_found");
    assert_eq!(e["detail"]["id"], json!(id));
}
