//! `monitor_list/save/delete/mute/show_run` and `run_history_list/get` over IPC.

use std::fs;

use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;

use super::fixture::*;
use crate::support::*;

fn status_of<'a>(list: &'a Value, m: &Value) -> &'a Value {
    let all = list.as_array().unwrap();
    let found = all.iter().find(|s| s["monitor"]["id"] == m["id"]);
    found.unwrap_or_else(|| panic!("{} not in {list}", m["id"]))
}

fn settings_file(fx: &MonFx) -> Value {
    let path = fx.data.path().join("settings.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn ac05_b_monitor_commands_notify_every_window_once_and_reload() {
    let fx = mon_fx();
    let sinks = [
        record(&fx.main, "settings://changed"),
        record(&fx.lt, "settings://changed"),
    ];
    let m = fx.save(&fx.monitor());
    for sink in &sinks {
        let got = settled(sink);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].to_string().contains("Health check"), "{}", got[0]);
    }
    assert!(fx.next_of(&m).is_some());
    ok(&fx.main, "monitor_mute", json!({ "id": m["id"] }));
    assert!(sinks.iter().all(|s| settled(s).len() == 2));

    let snapshot = ok(&fx.main, "settings_get", json!({}));
    let mut settings = snapshot["settings"].clone();
    settings["monitors"][0]["enabled"] = json!(false);
    let args = json!({ "settings": settings, "expectedRevision": snapshot["revision"] });
    ok(&fx.main, "settings_set", args);
    assert_eq!(fx.next_of(&m), None);

    ok(&fx.lt, "monitor_delete", json!({ "id": m["id"] }));
    for sink in &sinks {
        let got = settled(sink);
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(!got[3].to_string().contains("Health check"), "{}", got[3]);
    }
}

#[test]
fn ac16_a_monitor_list_is_of_the_callers_workspace_with_last_and_next() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    let (off, _) = fx.saved(|m| m["enabled"] = json!(false));
    let (_w2, lt2) = other(&fx);
    let foreign = ok(&lt2, "monitor_save", json!({ "monitor": fx.monitor() }));

    let list = ok(&fx.lt, "monitor_list", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");
    let s = status_of(&list, &m);
    assert_eq!(s["target_label"], "Auth › Me");
    assert!(s["last"].is_null(), "{s}");
    assert_eq!(s["next_unix_ms"], json!(fx.next_of(&m)));
    assert!(status_of(&list, &off)["next_unix_ms"].is_null());
    let theirs = ok(&lt2, "monitor_list", json!({}));
    assert_eq!(theirs.as_array().unwrap().len(), 1, "{theirs}");
    assert_eq!(theirs[0]["monitor"]["id"], foreign["id"]);

    fx.fire(now0 + 16 * MIN);
    fx.fire(now0 + 32 * MIN);
    let list = ok(&fx.lt, "monitor_list", json!({}));
    let last = &status_of(&list, &m)["last"];
    assert_eq!(last["outcome"], "failed", "{list}");
    assert_eq!(last["id"], fx.runs(&m)[0]["id"]);
}

#[test]
fn ac16_b_save_and_delete_write_settings_and_schedule_at_once() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    assert_eq!(settings_file(&fx)["monitors"][0]["id"], m["id"]);
    ok(&fx.lt, "monitor_delete", json!({ "id": m["id"] }));
    let monitors = &settings_file(&fx)["monitors"];
    assert!(
        monitors.as_array().is_none_or(|a| a.is_empty()),
        "{monitors}"
    );
    assert!(fx.fire(now0 + 16 * MIN).is_empty());
}

#[test]
fn ac16_c_mute_is_one_hour_from_now() {
    let fx = mon_fx();
    let m = fx.save(&fx.monitor());
    let now = now_ms();
    ok(&fx.main, "monitor_mute", json!({ "id": m["id"] }));
    let list = ok(&fx.lt, "monitor_list", json!({}));
    let until = status_of(&list, &m)["monitor"]["mute_until_ms"]
        .as_u64()
        .unwrap();
    let hour = 3_600_000;
    assert!(
        (now + hour - 5_000..=now_ms() + hour + 5_000).contains(&until),
        "{until}"
    );
}

#[test]
fn ac16_d_show_run_from_another_workspace_reuses_the_monitors_loadtest_window() {
    let fx = mon_fx();
    let m = fx.save(&fx.monitor());
    let (w2, _lt2) = other(&fx);
    let opens = record(&fx.lt, "loadtest://open");
    let count = fx.app.webview_windows().len();
    let run = Id::new();
    let args = json!({ "monitorId": m["id"], "runId": run });
    let label = ok(&w2, "monitor_show_run", args);
    assert_eq!(label, json!(fx.lt.label()));
    assert_eq!(fx.app.webview_windows().len(), count, "no new window");
    let got = settled(&opens);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["section"], "monitors");
    assert_eq!(got[0]["monitor_id"], m["id"]);
    assert_eq!(got[0]["run_id"], json!(run));
}

#[test]
fn ac16_e_run_history_is_of_the_callers_workspace_and_unknown_ids_are_coded() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    fx.fire(now0 + 16 * MIN);
    let runs = fx.runs(&m);
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["monitor_id"], m["id"]);
    let record = ok(&fx.lt, "run_history_get", json!({ "id": runs[0]["id"] }));
    assert_eq!(record["summary"]["id"], runs[0]["id"], "{record}");
    let (_w2, lt2) = other(&fx);
    let q = json!({ "query": { "monitor_id": null, "kind": null, "limit": 0 } });
    assert_eq!(ok(&lt2, "run_history_list", q), json!([]));

    let unknown = Id::new();
    let e = err(&fx.lt, "run_history_get", json!({ "id": unknown }));
    assert_eq!(
        (code(&e), &e["detail"]["id"]),
        ("run_history.not_found", &json!(unknown))
    );
    let e = err(&fx.main, "monitor_mute", json!({ "id": unknown }));
    assert_eq!(
        (code(&e), &e["detail"]["id"]),
        ("saved.not_found", &json!(unknown))
    );
}

#[test]
fn mute_from_another_workspaces_window_mutes_the_monitor_in_its_workspace() {
    let fx = mon_fx();
    let m = fx.save(&fx.monitor());
    let (w2, _lt2) = other(&fx);
    ok(&w2, "monitor_mute", json!({ "id": m["id"] }));
    let list = ok(&fx.lt, "monitor_list", json!({}));
    let until = &status_of(&list, &m)["monitor"]["mute_until_ms"];
    assert!(until.as_u64().is_some_and(|u| u > now_ms()), "{list}");
    assert_eq!(settings_file(&fx)["monitors"][0]["mute_until_ms"], *until);
}

#[test]
fn run_history_get_of_another_workspaces_run_is_not_found() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    fx.fire(now0 + 16 * MIN);
    let run = fx.runs(&m)[0]["id"].clone();
    let (_w2, lt2) = other(&fx);
    let e = err(&lt2, "run_history_get", json!({ "id": run }));
    assert_eq!(
        (code(&e), &e["detail"]["id"]),
        ("run_history.not_found", &run)
    );
}
